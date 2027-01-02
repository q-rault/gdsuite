//! Classes written with godot-rust, as any extension published for Godot would be.
use godot::classes::{Engine, INode2D, Node2D, Os, notify::CanvasItemNotification};
use godot::prelude::*;

struct Bindings;

#[gdextension]
unsafe impl ExtensionLibrary for Bindings {
    fn on_stage_init(stage: InitStage) {
        println!("init {stage:?}");
    }
    fn on_stage_deinit(stage: InitStage) {
        println!("deinit {stage:?}");
    }
}

/// A node with properties, signals, constants and every kind of callback.
#[derive(GodotClass)]
#[class(init, base=Node2D)]
struct Walker {
    #[export]
    #[init(val = 2)]
    step: i64,
    #[export]
    title: GString,
    #[export(range = (0.0, 10.0))]
    #[var(set = set_speed)]
    speed: f64,
    #[var(no_set)]
    frames: i64,
    base: Base<Node2D>,
}

#[godot_api]
impl Walker {
    #[constant]
    const LIMIT: i64 = 12;

    #[signal]
    fn walked(distance: i64, from: Vector2);

    #[func]
    fn set_speed(&mut self, speed: f64) {
        godot_print!("speed {} to {speed}", self.speed);
        self.speed = speed.min(10.0);
    }
    #[func]
    fn walk(&mut self, times: i64) -> Vector2 {
        let from = self.base().get_position();
        let to = from + Vector2::new((self.step * times) as f32, 0.5);
        self.base_mut().set_position(to);
        let distance = self.step * times;
        self.signals().walked().emit(distance, from);
        to
    }
    #[func]
    fn watch(&mut self) {
        self.signals()
            .walked()
            .connect_self(|this: &mut Self, distance, from| {
                godot_print!("{} walked {distance} from {from}", this.title);
            });
    }
    #[func]
    fn counter() -> Gd<Tally> {
        Tally::with(5)
    }
    #[func(gd_self)]
    fn children(this: Gd<Self>) -> Array<GString> {
        let children = this.get_children();
        children
            .iter_shared()
            .map(|c| GString::from(&c.get_name()))
            .collect()
    }
    #[func(virtual)]
    fn describe(&self, prefix: GString) -> GString {
        format!("{prefix}: native").as_str().into()
    }
    #[func]
    fn ask(&mut self) -> GString {
        self.describe("asked".into())
    }
}

#[godot_api]
impl INode2D for Walker {
    fn enter_tree(&mut self) {
        godot_print!("{} enters with step {}", self.base().get_name(), self.step);
    }
    fn ready(&mut self) {
        godot_print!("ready at {}", self.base().get_position());
    }
    fn process(&mut self, _delta: f64) {
        self.frames += 1;
    }
    fn exit_tree(&mut self) {
        godot_print!(
            "{} exits after {} frames",
            self.base().get_name(),
            self.frames
        );
    }
    fn on_notification(&mut self, what: CanvasItemNotification) {
        if what == CanvasItemNotification::PARENTED {
            godot_print!("parented");
        }
    }
}
impl Drop for Walker {
    fn drop(&mut self) {
        godot_print!("walker freed");
    }
}

/// An object that counts its references.
#[derive(GodotClass)]
#[class(base=RefCounted)]
struct Tally {
    #[var]
    count: i64,
    notes: VarDictionary,
    base: Base<RefCounted>,
}

#[godot_api]
impl IRefCounted for Tally {
    fn init(base: Base<RefCounted>) -> Self {
        Self {
            count: 0,
            notes: VarDictionary::new(),
            base,
        }
    }
    fn to_string(&self) -> GString {
        format!("Tally({})", self.count).as_str().into()
    }
}
#[godot_api]
impl Tally {
    #[func]
    fn add(&mut self, amount: i64) -> Gd<Self> {
        self.count += amount;
        self.to_gd()
    }
    #[func]
    fn note(&mut self, key: Variant, value: Variant) -> VarDictionary {
        self.notes.set(&key, &value);
        self.notes.clone()
    }
    #[func]
    fn holders(&self) -> i64 {
        self.base().get_reference_count().into()
    }
    fn with(count: i64) -> Gd<Self> {
        let mut made = Self::new_gd();
        made.bind_mut().count = count;
        made
    }
}
impl Drop for Tally {
    fn drop(&mut self) {
        godot_print!("tally freed at {}", self.count);
    }
}

/// What crosses between the engine and the extension.
#[derive(GodotClass)]
#[class(init, base=Object)]
struct Exchange {
    base: Base<Object>,
}

#[godot_api]
impl Exchange {
    #[func]
    fn same(value: Variant) -> Variant {
        value
    }
    #[func]
    fn describe(value: Variant) -> GString {
        format!("{:?} {value}", value.get_type()).as_str().into()
    }
    #[func]
    fn math(t: Transform3D, by: Vector3) -> Transform3D {
        t.translated_local(by)
    }
    #[func]
    fn basis(rows: Basis) -> Vector3 {
        rows.rows[1]
    }
    #[func]
    fn flat(t: Transform2D, color: Color, rect: Rect2i) -> Array<Variant> {
        varray![t.origin, color.r, rect.size, t.a]
    }
    #[func]
    fn bytes(mut data: PackedByteArray, numbers: PackedFloat32Array) -> Array<Variant> {
        for byte in data.as_mut_slice() {
            *byte = byte.wrapping_add(1);
        }
        let sum: f32 = numbers.as_slice().iter().sum();
        varray![&data, sum]
    }
    #[func]
    fn words(words: PackedStringArray, points: PackedVector2Array) -> GString {
        let words: Vec<String> = words.as_slice().iter().map(|w| w.to_string()).collect();
        let last = points.as_slice().last().copied().unwrap_or_default();
        format!("{} {last}", words.join("+")).as_str().into()
    }
    #[func]
    fn change(mut list: Array<Variant>, mut pairs: VarDictionary) {
        list.push(&"pushed".to_variant());
        list.set(0, &7.to_variant());
        pairs.set("added", &list);
        pairs.remove("old");
    }
    #[func]
    fn sum(list: Array<i64>) -> i64 {
        list.iter_shared().sum()
    }
    #[func]
    fn squares(count: i64) -> Array<i64> {
        (0..count).map(|i| i * i).collect()
    }
    #[func]
    fn text(text: GString, name: StringName, path: NodePath) -> GString {
        let upper = text.to_upper();
        format!(
            "{upper}|{}|{name}|{path}|{}",
            text.len(),
            path.get_name_count()
        )
        .as_str()
        .into()
    }
    #[func]
    fn invoke(callable: Callable, args: Array<Variant>) -> Variant {
        callable.callv(&args)
    }
    #[func]
    fn adder(amount: i64) -> Callable {
        Callable::from_fn("adder", move |args: &[&Variant]| {
            args.iter().map(|a| a.to::<i64>()).sum::<i64>() + amount
        })
    }
    #[func]
    fn emit(signal: Signal, value: Variant) {
        signal.emit(&[value]);
    }
    #[func]
    fn rename(mut node: Gd<Node>, name: GString) -> Option<Gd<Node>> {
        node.set_name(&StringName::from(&name));
        node.get_parent()
    }
    #[func]
    fn run(mut object: Gd<Object>, method: StringName) -> Variant {
        object.call(&method, &["native".to_variant()])
    }
    #[func]
    fn make() -> Gd<Node> {
        let mut parent = Node::new_alloc();
        parent.set_name("Made");
        let mut child = Node2D::new_alloc();
        child.set_name("Inside");
        child.set_position(Vector2::new(3.0, 4.0));
        parent.add_child(&child);
        parent
    }
    #[func]
    fn singletons() -> Array<Variant> {
        varray![
            Engine::singleton().is_editor_hint(),
            Os::singleton().get_cmdline_user_args().len() as i64,
        ]
    }
    #[func]
    fn fail() {
        panic!("on purpose");
    }
}
