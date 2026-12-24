//! What the mod's menu buttons share: the game's own reflected functions for making and reading widgets.
use crate::game::{Game, Obj, Value};

pub const VISIBLE: i64 = 0; // ESlateVisibility
pub const COLLAPSED: i64 = 1;
pub const SELF_HIT_TEST_INVISIBLE: i64 = 4;

/// The properties the designer sets on a menu button; its PreConstruct applies them.
const LOOK: [&str; 8] = [
    "WidthOverride",
    "HeightOverride",
    "b_TexOnlyVersion",
    "Material_ShapesFillLayer",
    "ShapeLayerOpacity_Unhovered",
    "ShapeLayerOpacity_Hovered",
    "Sound_OnClick",
    "Sound_OnHover",
];

/// Call a function that returns an object.
pub fn ask<'e>(game: &'e Game, on: Obj<'e>, function: &str, args: &[Value<'e>]) -> Option<Obj<'e>> {
    match game.call(on, function, args) {
        Ok(Value::Obj(o)) => Some(o),
        _ => None,
    }
}

pub fn object<'e>(game: &'e Game, on: Obj<'e>, path: &str) -> Option<Obj<'e>> {
    match game.get(on, path) {
        Ok(Value::Obj(o)) => Some(o),
        _ => None,
    }
}

pub fn float<'e>(game: &'e Game, on: Obj<'e>, path: &str) -> Option<f64> {
    match game.get(on, path) {
        Ok(Value::Float(f)) => Some(f),
        _ => None,
    }
}

pub fn local_player<'e>(game: &'e Game, context: Obj<'e>) -> Option<Obj<'e>> {
    let statics = game.find("/Script/Engine.Default__GameplayStatics")?;
    ask(game, statics, "GetPlayerController", &[Value::Obj(context), Value::Int(0)])
}

pub fn class_of<'e>(game: &'e Game, object: Obj<'e>) -> Option<Obj<'e>> {
    let statics = game.find("/Script/Engine.Default__GameplayStatics")?;
    ask(game, statics, "GetObjectClass", &[Value::Obj(object)])
}

/// The menu (title screen and lobby) has its own controller class; any other is a raid's.
pub fn in_menu<'e>(game: &'e Game, player: Obj<'e>) -> bool {
    class_of(game, player).is_some_and(|c| game.name(c) == "MenuPlayerController_C")
}

pub fn parent<'e>(game: &'e Game, widget: Obj<'e>) -> Option<Obj<'e>> {
    ask(game, widget, "GetParent", &[])
}

pub fn create<'e>(game: &'e Game, player: Obj<'e>, class: Obj<'e>) -> Option<Obj<'e>> {
    let library = game.find("/Script/UMG.Default__WidgetBlueprintLibrary")?;
    ask(game, library, "Create", &[Value::Obj(player), Value::Obj(class), Value::Obj(player)])
}

/// A plain engine widget (a box, a spacer), owned by `outer`.
pub fn spawn<'e>(game: &'e Game, class_path: &str, outer: Obj<'e>) -> Option<Obj<'e>> {
    let statics = game.find("/Script/Engine.Default__GameplayStatics")?;
    let class = game.find(class_path)?;
    ask(game, statics, "SpawnObject", &[Value::Obj(class), Value::Obj(outer)])
}

pub fn add<'e>(game: &'e Game, panel: Obj<'e>, function: &str, child: Obj<'e>) -> Option<Obj<'e>> {
    ask(game, panel, function, &[Value::Obj(child)])
}

pub fn visibility<'e>(game: &'e Game, widget: Obj<'e>, value: i64) {
    let _ = game.call(widget, "SetVisibility", &[Value::Int(value)]);
}

pub fn set_label<'e>(game: &'e Game, button: Obj<'e>, text: &str) {
    if let Some(block) = object(game, button, "Txt_Main") {
        let _ = game.call(block, "SetText", &[Value::Str(text.to_string())]);
    }
}

pub fn pre_construct<'e>(game: &'e Game, widget: Obj<'e>) {
    let _ = game.call(widget, "PreConstruct", &[Value::Bool(false)]);
}

pub fn copy_look<'e>(game: &'e Game, from: Obj<'e>, to: Obj<'e>) {
    for name in LOOK {
        let _ = game.set(to, name, Value::Prop(from, name));
    }
    pre_construct(game, to);
}

/// The same padding and alignment in `slot` as the widget `like` has.
pub fn copy_slot<'e>(game: &'e Game, slot: Obj<'e>, like: Obj<'e>, aligns: &[(&str, &str)]) {
    let _ = game.call(slot, "SetPadding", &[Value::Prop(like, "Slot.Padding")]);
    for (function, path) in aligns {
        if let Ok(value) = game.get(like, path) {
            let _ = game.call(slot, function, &[value]);
        }
    }
}

#[cfg(test)]
pub(crate) mod fakeui {
    //! A widget tree over the fake game: parents, children, classes and widget creation.
    use crate::game::fake::{self, Rec};
    use crate::game::Game;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    pub const PLAYER: usize = 30;
    pub const MENU_CLASS: usize = 40;

    #[derive(Default)]
    pub struct Tree {
        pub children: HashMap<usize, Vec<usize>>,
        pub next: usize,
    }
    impl Tree {
        pub fn parent(&self, id: usize) -> usize {
            self.children.iter().find(|(_, c)| c.contains(&id)).map_or(0, |(p, _)| *p)
        }
    }
    pub type Ui = Rc<RefCell<Tree>>;

    fn obj(args: &[Rec], i: usize) -> usize {
        match args.get(i) {
            Some(Rec::Obj(o)) => *o,
            _ => 0,
        }
    }

    pub fn ui() -> (Game, Ui) {
        fake::reset();
        for (path, id) in [
            ("/Script/UMG.Default__WidgetBlueprintLibrary", 1),
            ("/Script/Engine.Default__GameplayStatics", 2),
            ("/Script/Engine.Default__KismetSystemLibrary", 3),
            ("/Script/UMG.SizeBox", 4),
            ("/Script/UMG.Spacer", 5),
        ] {
            fake::object(path, id);
        }
        fake::named(MENU_CLASS, "MenuPlayerController_C");
        let ui: Ui = Ui::default();
        ui.borrow_mut().next = 100;
        let t = ui.clone();
        let created = move || {
            t.borrow_mut().next += 1;
            t.borrow().next
        };
        let make = created.clone();
        fake::script("Create", move |_| Ok(Rec::Obj(make())));
        let make = created.clone();
        fake::script("SpawnObject", move |_| Ok(Rec::Obj(make())));
        fake::script("GetPlayerController", |_| Ok(Rec::Obj(PLAYER)));
        // a widget's class is 1000 + its id, unless a test says otherwise
        fake::script("GetObjectClass", |args| Ok(Rec::Obj(if obj(args, 0) == PLAYER { MENU_CLASS } else { 1000 + obj(args, 0) })));
        let t = ui.clone();
        fake::script_on("GetParent", move |on, _| Ok(Rec::Obj(t.borrow().parent(on))));
        let t = ui.clone();
        fake::script_on("GetChildrenCount", move |on, _| Ok(Rec::Int(t.borrow().children.get(&on).map_or(0, Vec::len) as i64)));
        let t = ui.clone();
        fake::script_on("GetChildAt", move |on, args| {
            let i = match args[0] {
                Rec::Int(i) => i as usize,
                _ => 0,
            };
            Ok(Rec::Obj(t.borrow().children.get(&on).and_then(|c| c.get(i)).copied().unwrap_or(0)))
        });
        for function in ["AddChildToHorizontalBox", "AddChildToVerticalBox", "AddChild"] {
            let t = ui.clone();
            fake::script_on(function, move |on, args| {
                let child = obj(args, 0);
                t.borrow_mut().children.entry(on).or_default().push(child);
                Ok(Rec::Obj(5000 + child)) // its slot
            });
        }
        (unsafe { Game::new(&fake::API) }.unwrap(), ui)
    }

    /// What `function` was called with on `id`, in order.
    pub fn calls_on(id: usize, function: &str) -> Vec<Vec<Rec>> {
        fake::calls().into_iter().filter(|c| c.0 == id && c.1 == function).map(|c| c.2).collect()
    }

    /// The label last set on a button (its `Txt_Main` is 9000 + its id, see `labelled`).
    pub fn label(button: usize) -> String {
        match calls_on(9000 + button, "SetText").last().map(|a| a[0].clone()) {
            Some(Rec::Str(s)) => s,
            _ => String::new(),
        }
    }

    /// Give the buttons that may be created a text block each.
    pub fn labelled() {
        for id in 101..140 {
            fake::prop(id, "Txt_Main", Rec::Obj(9000 + id));
        }
    }
}
