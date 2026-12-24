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
}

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
        let args: Vec<PveValue> = args.iter().map(raw).collect();
        let mut ret = PveValue { kind: PVE_NONE, pad: 0, v: PveData { i: 0 } };
        // `args` borrows the strings of the caller's values, which live until the call returns
        let code = unsafe { (self.api.call)(on.ptr, PveStr::new(function), args.as_ptr(), args.len(), &mut ret) };
        match code {
            PVE_OK => Ok(unsafe { value(&ret) }),
            PVE_NO_OBJECT => Err(CallError::NoObject),
            PVE_NO_FUNCTION => Err(CallError::NoFunction),
            PVE_ARG_COUNT => Err(CallError::ArgCount),
            PVE_ARG_TYPE => Err(CallError::ArgType),
            _ => Err(CallError::RetType),
        }
    }

    /// Ask for an event each time `class`'s `function` runs. Only during init.
    pub fn watch(&self, class: &str, function: &str) -> Option<u32> {
        let id = unsafe { (self.api.watch)(PveStr::new(class), PveStr::new(function)) };
        (id != 0).then_some(id)
    }
}

fn raw(value: &Value) -> PveValue {
    let (kind, v) = match value {
        Value::None => (PVE_NONE, PveData { i: 0 }),
        Value::Obj(o) => (PVE_OBJ, PveData { obj: o.ptr }),
        Value::Bool(b) => (PVE_BOOL, PveData { i: *b as i64 }),
        Value::Int(i) => (PVE_INT, PveData { i: *i }),
        Value::Float(f) => (PVE_FLOAT, PveData { f: *f }),
        Value::Str(s) => (PVE_STR, PveData { str: PveStr::new(s) }),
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
    }

    type Script = Box<dyn FnMut(&[Rec]) -> Result<Rec, i32>>;

    #[derive(Default)]
    struct Fake {
        objects: HashMap<String, usize>,
        scripts: HashMap<String, Script>,
        calls: Vec<(usize, String, Vec<Rec>)>,
        logs: Vec<String>,
        watches: Vec<(String, String)>,
    }

    thread_local!(static FAKE: RefCell<Fake> = RefCell::new(Fake::default()));

    pub fn reset() {
        FAKE.with(|f| *f.borrow_mut() = Fake::default());
    }
    pub fn object(path: &str, id: usize) {
        FAKE.with(|f| f.borrow_mut().objects.insert(path.to_string(), id));
    }
    /// What a function answers. A function with no script answers nothing (PVE_NONE).
    pub fn script(function: &str, s: impl FnMut(&[Rec]) -> Result<Rec, i32> + 'static) {
        FAKE.with(|f| f.borrow_mut().scripts.insert(function.to_string(), Box::new(s)));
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
            _ => Rec::None,
        }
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
        let answer = script(&args);
        FAKE.with(|f| {
            f.borrow_mut().scripts.entry(name).or_insert(script);
        });
        match answer {
            Err(code) => code,
            Ok(value) => {
                let (kind, v) = match value {
                    Rec::Obj(o) => (PVE_OBJ, PveData { obj: o }),
                    Rec::Bool(b) => (PVE_BOOL, PveData { i: b as i64 }),
                    Rec::Int(i) => (PVE_INT, PveData { i }),
                    Rec::Float(x) => (PVE_FLOAT, PveData { f: x }),
                    Rec::None | Rec::Str(_) => (PVE_NONE, PveData { i: 0 }),
                };
                (*ret).kind = kind;
                (*ret).v = v;
                PVE_OK
            }
        }
    }
    unsafe extern "C" fn watch(class: PveStr, function: PveStr) -> u32 {
        let pair = (class.text(), function.text());
        FAKE.with(|f| {
            let mut f = f.borrow_mut();
            f.watches.push(pair);
            f.watches.len() as u32
        })
    }

    pub static API: PveApi = PveApi { version: PVE_ABI_VERSION, log, find_object, call, watch };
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
    fn wrong_abi_version_refused() {
        let old = PveApi { version: 2, ..fake::API };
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
}
