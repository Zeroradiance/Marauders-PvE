//! Safe wrapper over the bridge's C interface.
use std::marker::PhantomData;

use crate::abi::*;

/// A game object, valid only during the event that is running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obj<'e> {
    ptr: PveObj,
    event: PhantomData<&'e ()>,
}

impl<'e> Obj<'e> {
    pub(crate) fn new(ptr: PveObj) -> Option<Obj<'e>> {
        (ptr != 0).then_some(Obj { ptr, event: PhantomData })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value<'e> {
    None,
    Obj(Obj<'e>),
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Vec2(f32, f32),
    /// The value of an object's property, copied (structs included).
    Prop(Obj<'e>, &'static str),
}

/// A weak handle to an object, for keeping it between events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handle(u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CallError {
    NoObject,
    NoFunction,
    ArgCount,
    ArgType,
    RetType,
}

pub struct Game {
    api: PveApi,
}

impl Game {
    /// None if the bridge speaks another version of the interface.
    ///
    /// # Safety
    /// `api` must be null or point at the bridge's `PveApi`, whose functions outlive the mod.
    pub unsafe fn new(api: *const PveApi) -> Option<Game> {
        // the version is read alone first: another version may have another shape
        if api.is_null() || *(api as *const u32) != PVE_ABI_VERSION {
            return None;
        }
        Some(Game { api: *api })
    }

    pub fn log(&self, line: &str) {
        unsafe { (self.api.log)(PveStr::new(line)) }
    }

    pub fn find<'e>(&'e self, path: &str) -> Option<Obj<'e>> {
        Obj::new(unsafe { (self.api.find_object)(PveStr::new(path)) })
    }

    pub fn call<'e>(&'e self, on: Obj<'e>, function: &str, args: &[Value<'e>]) -> Result<Value<'e>, CallError> {
        // the PveProp records the values point at, then the values
        let props: Vec<PveProp> = args
            .iter()
            .filter_map(|a| match a {
                Value::Prop(obj, path) => Some(PveProp { obj: obj.ptr, path: PveStr::new(path) }),
                _ => None,
            })
            .collect();
        let mut prop = props.iter();
        let args: Vec<PveValue> = args.iter().map(|a| raw(a, &mut prop)).collect();
        let mut ret = nothing();
        // `args` borrows the strings of the caller's values, which live until the call returns
        let code = unsafe { (self.api.call)(on.ptr, PveStr::new(function), args.as_ptr(), args.len(), &mut ret) };
        check(code)?;
        Ok(unsafe { value(&ret) })
    }

    pub fn get<'e>(&'e self, on: Obj<'e>, path: &str) -> Result<Value<'e>, CallError> {
        let mut ret = nothing();
        check(unsafe { (self.api.get)(on.ptr, PveStr::new(path), &mut ret) })?;
        Ok(unsafe { value(&ret) })
    }

    pub fn set<'e>(&'e self, on: Obj<'e>, name: &str, new: Value<'e>) -> Result<(), CallError> {
        let props: Vec<PveProp> = match &new {
            Value::Prop(obj, path) => vec![PveProp { obj: obj.ptr, path: PveStr::new(path) }],
            _ => Vec::new(),
        };
        let new = raw(&new, &mut props.iter());
        check(unsafe { (self.api.set)(on.ptr, PveStr::new(name), &new) })
    }

    pub fn name<'e>(&'e self, on: Obj<'e>) -> String {
        let mut ret = nothing();
        if unsafe { (self.api.name)(on.ptr, &mut ret) } != PVE_OK {
            return String::new();
        }
        match unsafe { value(&ret) } {
            Value::Str(s) => s,
            _ => String::new(),
        }
    }

    pub fn keep(&self, obj: Obj<'_>) -> Option<Handle> {
        let handle = unsafe { (self.api.keep)(obj.ptr) };
        (handle != 0).then_some(Handle(handle))
    }

    pub fn resolve<'e>(&'e self, handle: Handle) -> Option<Obj<'e>> {
        Obj::new(unsafe { (self.api.resolve)(handle.0) })
    }

    /// Ask for an event each time `class`'s `function` runs. Only during init.
    pub fn watch(&self, class: &str, function: &str) -> Option<u32> {
        let id = unsafe { (self.api.watch)(PveStr::new(class), PveStr::new(function)) };
        (id != 0).then_some(id)
    }
}

fn nothing() -> PveValue {
    PveValue { kind: PVE_NONE, pad: 0, v: PveData { i: 0 } }
}

fn check(code: i32) -> Result<(), CallError> {
    match code {
        PVE_OK => Ok(()),
        PVE_NO_OBJECT => Err(CallError::NoObject),
        PVE_NO_FUNCTION => Err(CallError::NoFunction),
        PVE_ARG_COUNT => Err(CallError::ArgCount),
        PVE_ARG_TYPE => Err(CallError::ArgType),
        _ => Err(CallError::RetType),
    }
}

/// `props` yields the PveProp record of each `Value::Prop`, in order.
fn raw<'p>(value: &Value, props: &mut impl Iterator<Item = &'p PveProp>) -> PveValue {
    let (kind, v) = match value {
        Value::None => (PVE_NONE, PveData { i: 0 }),
        Value::Obj(o) => (PVE_OBJ, PveData { obj: o.ptr }),
        Value::Bool(b) => (PVE_BOOL, PveData { i: *b as i64 }),
        Value::Int(i) => (PVE_INT, PveData { i: *i }),
        Value::Float(f) => (PVE_FLOAT, PveData { f: *f }),
        Value::Str(s) => (PVE_STR, PveData { str: PveStr::new(s) }),
        Value::Vec2(x, y) => (PVE_VEC2, PveData { i: (x.to_bits() as u64 | (y.to_bits() as u64) << 32) as i64 }),
        Value::Prop(..) => (PVE_PROP, PveData { prop: props.next().expect("one record per Prop") }),
    };
    PveValue { kind, pad: 0, v }
}

/// # Safety
/// `value.v` must hold what `value.kind` says.
unsafe fn value<'e>(value: &PveValue) -> Value<'e> {
    match value.kind {
        PVE_OBJ => Obj::new(value.v.obj).map_or(Value::None, Value::Obj),
        PVE_BOOL => Value::Bool(value.v.i != 0),
        PVE_INT => Value::Int(value.v.i),
        PVE_FLOAT => Value::Float(value.v.f),
        PVE_STR => Value::Str(value.v.str.text()),
        _ => Value::None,
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A `PveApi` over thread-local state, so the mod's logic runs without the game.
    use crate::abi::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Rec {
        None,
        Obj(usize),
        Bool(bool),
        Int(i64),
        Float(f64),
        Str(String),
        Vec2(f32, f32),
        Prop(usize, String),
    }

    type Script = Box<dyn FnMut(usize, &[Rec]) -> Result<Rec, i32>>;

    #[derive(Default)]
    struct Fake {
        objects: HashMap<String, usize>,
        scripts: HashMap<String, Script>,
        calls: Vec<(usize, String, Vec<Rec>)>,
        logs: Vec<String>,
        watches: Vec<(String, String)>,
        names: HashMap<usize, String>,
        props: HashMap<(usize, String), Rec>,
        sets: Vec<(usize, String, Rec)>,
        dead: Vec<usize>,
        returned: String, // the string of the last get or name
    }

    thread_local!(static FAKE: RefCell<Fake> = RefCell::new(Fake::default()));

    pub fn reset() {
        FAKE.with(|f| *f.borrow_mut() = Fake::default());
    }
    pub fn object(path: &str, id: usize) {
        FAKE.with(|f| f.borrow_mut().objects.insert(path.to_string(), id));
    }
    /// What a function answers. A function with no script answers nothing (PVE_NONE).
    pub fn script(function: &str, mut s: impl FnMut(&[Rec]) -> Result<Rec, i32> + 'static) {
        script_on(function, move |_, args| s(args));
    }
    /// The same, told which object the function was called on.
    pub fn script_on(function: &str, s: impl FnMut(usize, &[Rec]) -> Result<Rec, i32> + 'static) {
        FAKE.with(|f| f.borrow_mut().scripts.insert(function.to_string(), Box::new(s)));
    }
    pub fn named(id: usize, name: &str) {
        FAKE.with(|f| f.borrow_mut().names.insert(id, name.to_string()));
    }
    pub fn prop(id: usize, path: &str, value: Rec) {
        FAKE.with(|f| f.borrow_mut().props.insert((id, path.to_string()), value));
    }
    pub fn sets() -> Vec<(usize, String, Rec)> {
        FAKE.with(|f| f.borrow().sets.clone())
    }
    pub fn destroy(id: usize) {
        FAKE.with(|f| f.borrow_mut().dead.push(id));
    }
    pub fn calls() -> Vec<(usize, String, Vec<Rec>)> {
        FAKE.with(|f| f.borrow().calls.clone())
    }
    pub fn logs() -> Vec<String> {
        FAKE.with(|f| f.borrow().logs.clone())
    }
    pub fn watches() -> Vec<(String, String)> {
        FAKE.with(|f| f.borrow().watches.clone())
    }

    unsafe extern "C" fn log(line: PveStr) {
        let line = line.text();
        FAKE.with(|f| f.borrow_mut().logs.push(line));
    }
    unsafe extern "C" fn find_object(path: PveStr) -> PveObj {
        let path = path.text();
        FAKE.with(|f| f.borrow().objects.get(&path).copied().unwrap_or(0))
    }
    unsafe fn rec(v: &PveValue) -> Rec {
        match v.kind {
            PVE_OBJ => Rec::Obj(v.v.obj),
            PVE_BOOL => Rec::Bool(v.v.i != 0),
            PVE_INT => Rec::Int(v.v.i),
            PVE_FLOAT => Rec::Float(v.v.f),
            PVE_STR => Rec::Str(v.v.str.text()),
            PVE_VEC2 => Rec::Vec2(f32::from_bits(v.v.i as u32), f32::from_bits((v.v.i as u64 >> 32) as u32)),
            PVE_PROP => Rec::Prop((*v.v.prop).obj, (*v.v.prop).path.text()),
            _ => Rec::None,
        }
    }
    unsafe fn answer(value: Rec, ret: *mut PveValue) {
        let (kind, v) = match value {
            Rec::Obj(o) => (PVE_OBJ, PveData { obj: o }),
            Rec::Bool(b) => (PVE_BOOL, PveData { i: b as i64 }),
            Rec::Int(i) => (PVE_INT, PveData { i }),
            Rec::Float(x) => (PVE_FLOAT, PveData { f: x }),
            Rec::Str(s) => FAKE.with(|f| {
                let mut f = f.borrow_mut();
                f.returned = s;
                (PVE_STR, PveData { str: PveStr::new(&f.returned) })
            }),
            Rec::None | Rec::Vec2(..) | Rec::Prop(..) => (PVE_NONE, PveData { i: 0 }),
        };
        (*ret).kind = kind;
        (*ret).v = v;
    }
    unsafe extern "C" fn call(on: PveObj, function: PveStr, args: *const PveValue, n: usize, ret: *mut PveValue) -> i32 {
        let name = function.text();
        let args: Vec<Rec> = (0..n).map(|i| rec(&*args.add(i))).collect();
        let script = FAKE.with(|f| {
            let mut f = f.borrow_mut();
            f.calls.push((on, name.clone(), args.clone()));
            f.scripts.remove(&name)
        });
        let Some(mut script) = script else {
            (*ret).kind = PVE_NONE;
            return PVE_OK;
        };
        let result = script(on, &args);
        FAKE.with(|f| {
            f.borrow_mut().scripts.entry(name).or_insert(script);
        });
        match result {
            Err(code) => code,
            Ok(value) => {
                answer(value, ret);
                PVE_OK
            }
        }
    }
    unsafe extern "C" fn get(on: PveObj, path: PveStr, ret: *mut PveValue) -> i32 {
        let key = (on, path.text());
        match FAKE.with(|f| f.borrow().props.get(&key).cloned()) {
            Some(value) => {
                answer(value, ret);
                PVE_OK
            }
            None => PVE_NO_FUNCTION,
        }
    }
    unsafe extern "C" fn set(on: PveObj, name: PveStr, value: *const PveValue) -> i32 {
        let (name, value) = (name.text(), rec(&*value));
        FAKE.with(|f| {
            let mut f = f.borrow_mut();
            f.props.insert((on, name.clone()), value.clone());
            f.sets.push((on, name, value));
        });
        PVE_OK
    }
    unsafe extern "C" fn name(on: PveObj, ret: *mut PveValue) -> i32 {
        let name = FAKE.with(|f| f.borrow().names.get(&on).cloned().unwrap_or_default());
        answer(Rec::Str(name), ret);
        PVE_OK
    }
    unsafe extern "C" fn keep(on: PveObj) -> u64 {
        on as u64
    }
    unsafe extern "C" fn resolve(handle: u64) -> PveObj {
        let id = handle as usize;
        FAKE.with(|f| if f.borrow().dead.contains(&id) { 0 } else { id })
    }
    unsafe extern "C" fn watch(class: PveStr, function: PveStr) -> u32 {
        let pair = (class.text(), function.text());
        FAKE.with(|f| {
            let mut f = f.borrow_mut();
            f.watches.push(pair);
            f.watches.len() as u32
        })
    }

    pub static API: PveApi =
        PveApi { version: PVE_ABI_VERSION, log, find_object, call, watch, get, set, name, keep, resolve };
}

#[cfg(test)]
mod tests {
    use super::fake::{self, Rec};
    use super::*;

    fn game() -> Game {
        fake::reset();
        unsafe { Game::new(&fake::API) }.unwrap()
    }

    #[test]
    fn abi_layout_matches_header() {
        assert_eq!(std::mem::size_of::<PveValue>(), 24);
        assert_eq!(std::mem::offset_of!(PveValue, v), 8);
    }

    #[test]
    fn version_1_is_refused() {
        let old = PveApi { version: 1, ..fake::API };
        assert!(unsafe { Game::new(&old) }.is_none());
    }

    #[test]
    fn call_passes_arguments_and_returns_value() {
        let game = game();
        fake::object("/Script/A.Default__B", 7);
        fake::script("F", |_| Ok(Rec::Float(1.5)));
        let on = game.find("/Script/A.Default__B").unwrap();
        let ret = game.call(on, "F", &[Value::Obj(on), Value::Int(0), Value::Str("a b".into())]);
        assert!(matches!(ret, Ok(Value::Float(x)) if x == 1.5));
        assert_eq!(fake::calls(), vec![(7, "F".to_string(), vec![Rec::Obj(7), Rec::Int(0), Rec::Str("a b".into())])]);
        assert!(game.find("/Script/A.Missing").is_none());
    }

    #[test]
    fn call_error_is_reported() {
        let game = game();
        fake::object("x", 1);
        fake::script("F", |_| Err(PVE_ARG_COUNT));
        let on = game.find("x").unwrap();
        assert!(matches!(game.call(on, "F", &[]), Err(CallError::ArgCount)));
    }

    #[test]
    fn get_reads_a_property() {
        let game = game();
        fake::object("x", 1);
        fake::prop(1, "Slot.Padding.Left", Rec::Float(2.0));
        fake::prop(1, "Txt", Rec::Str("QUIT".into()));
        fake::named(1, "Btn_3");
        let on = game.find("x").unwrap();
        assert_eq!(game.get(on, "Slot.Padding.Left"), Ok(Value::Float(2.0)));
        assert_eq!(game.get(on, "Txt"), Ok(Value::Str("QUIT".into())));
        assert_eq!(game.get(on, "Nope"), Err(CallError::NoFunction));
        assert_eq!(game.name(on), "Btn_3");
    }

    #[test]
    fn set_is_recorded_and_read_back() {
        let game = game();
        fake::object("x", 1);
        let on = game.find("x").unwrap();
        assert_eq!(game.set(on, "WidthToUse", Value::Float(130.0)), Ok(()));
        assert_eq!(fake::sets(), vec![(1, "WidthToUse".to_string(), Rec::Float(130.0))]);
        assert_eq!(game.get(on, "WidthToUse"), Ok(Value::Float(130.0)));
    }

    #[test]
    fn vec2_and_prop_arguments_arrive() {
        let game = game();
        fake::object("x", 1);
        let on = game.find("x").unwrap();
        game.call(on, "F", &[Value::Vec2(1.5, -2.0), Value::Prop(on, "Gap.Size"), Value::Prop(on, "Slot")]).unwrap();
        assert_eq!(
            fake::calls()[0].2,
            vec![Rec::Vec2(1.5, -2.0), Rec::Prop(1, "Gap.Size".into()), Rec::Prop(1, "Slot".into())]
        );
    }

    #[test]
    fn dead_handle_resolves_to_none() {
        let game = game();
        fake::object("x", 1);
        let on = game.find("x").unwrap();
        let handle = game.keep(on).unwrap();
        assert!(game.resolve(handle) == Some(on));
        fake::destroy(1);
        assert!(game.resolve(handle).is_none());
    }
}
