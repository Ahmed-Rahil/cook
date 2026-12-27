use crate::bytecode::FnProto;
use crate::vm::VM;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

/// Thread-safe sendable snapshot used to cross OS thread boundaries for `spawn`/`chill`/`channel`.
#[derive(Debug, Clone)]
pub enum SendValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Ghost,
    Str(String),
    List(Vec<SendValue>),
    Map(Vec<(String, SendValue)>),
    Range { start: i64, end: i64, inclusive: bool },
    Error { message: String, kind: String },
}

impl SendValue {
    pub fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Int(x) => Ok(SendValue::Int(*x)),
            Value::Float(x) => Ok(SendValue::Float(*x)),
            Value::Bool(x) => Ok(SendValue::Bool(*x)),
            Value::Ghost => Ok(SendValue::Ghost),
            Value::Str(s) => Ok(SendValue::Str(s.clone())),
            Value::List(items) => {
                let mut out = Vec::with_capacity(items.borrow().len());
                for item in items.borrow().iter() {
                    out.push(SendValue::from_value(item)?);
                }
                Ok(SendValue::List(out))
            }
            Value::Map(entries) => {
                let mut out = Vec::with_capacity(entries.borrow().len());
                for (k, val) in entries.borrow().iter() {
                    out.push((k.clone(), SendValue::from_value(val)?));
                }
                Ok(SendValue::Map(out))
            }
            Value::Range { start, end, inclusive } => Ok(SendValue::Range {
                start: *start,
                end: *end,
                inclusive: *inclusive,
            }),
            Value::Error { message, kind, .. } => Ok(SendValue::Error {
                message: message.clone(),
                kind: kind.clone(),
            }),
            other => Err(format!("cannot send value of type `{}` across threads", other.type_name())),
        }
    }

    pub fn into_value(self) -> Value {
        match self {
            SendValue::Int(x) => Value::Int(x),
            SendValue::Float(x) => Value::Float(x),
            SendValue::Bool(x) => Value::Bool(x),
            SendValue::Ghost => Value::Ghost,
            SendValue::Str(s) => Value::Str(s),
            SendValue::List(items) => Value::new_list(items.into_iter().map(|i| i.into_value()).collect()),
            SendValue::Map(entries) => Value::new_map(entries.into_iter().map(|(k, v)| (k, v.into_value())).collect()),
            SendValue::Range { start, end, inclusive } => Value::Range { start, end, inclusive },
            SendValue::Error { message, kind } => Value::Error { message, kind, stack: Vec::new() },
        }
    }
}

pub type NativeFnPtr = Rc<dyn Fn(&mut VM, Vec<Value>) -> Result<Value, String>>;

#[derive(Clone)]
pub struct NativeFn {
    pub name: String,
    pub func: NativeFnPtr,
}

impl fmt::Debug for NativeFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<native {}>", self.name)
    }
}

#[derive(Debug, Clone)]
pub struct UpvalueObj {
    pub location: Option<usize>, // Some(stack_idx) while open
    pub closed: Value,
}

#[derive(Debug, Clone)]
pub struct Closure {
    pub proto: Rc<FnProto>,
    pub upvalues: Vec<Rc<RefCell<UpvalueObj>>>,
}

#[derive(Debug, Clone)]
pub struct Blueprint {
    pub name: String,
    pub fields: Vec<String>,
    pub parent: Option<Rc<Blueprint>>,
    pub methods: Rc<RefCell<Vec<(String, Value)>>>,
    pub static_methods: Rc<RefCell<Vec<(String, Value)>>>,
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub blueprint: Rc<Blueprint>,
    pub fields: Vec<(String, Value)>,
}

impl Instance {
    pub fn get_field(&self, name: &str) -> Option<Value> {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    pub fn set_field(&mut self, name: String, val: Value) {
        if let Some((_, existing)) = self.fields.iter_mut().find(|(k, _)| k == &name) {
            *existing = val;
        } else {
            self.fields.push((name, val));
        }
    }
}

impl Blueprint {
    pub fn find_method(&self, name: &str) -> Option<Value> {
        if let Some((_, m)) = self.methods.borrow().iter().find(|(k, _)| k == name) {
            return Some(m.clone());
        }
        self.parent.as_ref().and_then(|p| p.find_method(name))
    }

    pub fn find_static_method(&self, name: &str) -> Option<Value> {
        if let Some((_, m)) = self.static_methods.borrow().iter().find(|(k, _)| k == name) {
            return Some(m.clone());
        }
        self.parent.as_ref().and_then(|p| p.find_static_method(name))
    }
}

pub enum TaskState {
    Running(JoinHandle<Result<SendValue, String>>),
    Ready(Result<SendValue, String>),
    Resolved(Result<Value, String>),
}

pub struct TaskHandle {
    pub state: RefCell<TaskState>,
}

impl fmt::Debug for TaskHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<task>")
    }
}

impl TaskHandle {
    pub fn from_handle(handle: JoinHandle<Result<SendValue, String>>) -> Self {
        Self {
            state: RefCell::new(TaskState::Running(handle)),
        }
    }

    pub fn from_resolved(val: Result<Value, String>) -> Self {
        Self {
            state: RefCell::new(TaskState::Resolved(val)),
        }
    }

    pub fn is_done(&self) -> bool {
        match &*self.state.borrow() {
            TaskState::Running(h) => h.is_finished(),
            TaskState::Ready(_) | TaskState::Resolved(_) => true,
        }
    }

    pub fn join(&self) -> Result<Value, String> {
        let current = std::mem::replace(
            &mut *self.state.borrow_mut(),
            TaskState::Resolved(Ok(Value::Ghost)),
        );
        let res = match current {
            TaskState::Running(h) => match h.join() {
                Ok(r) => r.map(|sv| sv.into_value()),
                Err(_) => Err("background task panicked — completely cooked".to_string()),
            },
            TaskState::Ready(r) => r.map(|sv| sv.into_value()),
            TaskState::Resolved(r) => r,
        };
        *self.state.borrow_mut() = TaskState::Resolved(res.clone());
        res
    }
}

pub struct ChannelHandle {
    pub tx: Mutex<Option<mpsc::Sender<SendValue>>>,
    pub rx: Mutex<mpsc::Receiver<SendValue>>,
}

impl fmt::Debug for ChannelHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<channel>")
    }
}

impl ChannelHandle {
    pub fn new() -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        Arc::new(Self {
            tx: Mutex::new(Some(tx)),
            rx: Mutex::new(rx),
        })
    }

    pub fn send(&self, val: SendValue) -> Result<(), String> {
        let guard = self.tx.lock().map_err(|_| "channel lock poisoned".to_string())?;
        if let Some(ref tx) = *guard {
            tx.send(val).map_err(|_| "channel closed".to_string())
        } else {
            Err("channel already closed".to_string())
        }
    }

    pub fn recv(&self) -> Result<SendValue, String> {
        let guard = self.rx.lock().map_err(|_| "channel lock poisoned".to_string())?;
        #[cfg(target_arch = "wasm32")]
        {
            match guard.try_recv() {
                Ok(v) => Ok(v),
                Err(mpsc::TryRecvError::Empty) => Err(
                    "channel is empty — blocking recv() would deadlock in the single-threaded browser WASM sandbox"
                        .to_string(),
                ),
                Err(mpsc::TryRecvError::Disconnected) => Err("channel closed".to_string()),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            guard.recv().map_err(|_| "channel closed".to_string())
        }
    }

    pub fn try_recv(&self) -> Option<SendValue> {
        let guard = self.rx.lock().ok()?;
        guard.try_recv().ok()
    }

    pub fn close(&self) {
        if let Ok(mut guard) = self.tx.lock() {
            *guard = None;
        }
    }
}

#[derive(Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Ghost,
    Str(String),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<Vec<(String, Value)>>>),
    Range {
        start: i64,
        end: i64,
        inclusive: bool,
    },
    Closure(Rc<Closure>),
    NativeFn(Rc<NativeFn>),
    Blueprint(Rc<Blueprint>),
    Instance(Rc<RefCell<Instance>>),
    BoundMethod {
        receiver: Box<Value>,
        method: Box<Value>,
    },
    Module {
        name: String,
        exports: Rc<RefCell<Vec<(String, Value)>>>,
    },
    Task(Rc<TaskHandle>),
    Channel(Arc<ChannelHandle>),
    Error {
        message: String,
        kind: String,
        stack: Vec<String>,
    },
}

impl Value {
    pub fn new_list(items: Vec<Value>) -> Self {
        Value::List(Rc::new(RefCell::new(items)))
    }

    pub fn new_map(entries: Vec<(String, Value)>) -> Self {
        Value::Map(Rc::new(RefCell::new(entries)))
    }

    pub fn new_native(name: impl Into<String>, f: impl Fn(&mut VM, Vec<Value>) -> Result<Value, String> + 'static) -> Self {
        Value::NativeFn(Rc::new(NativeFn {
            name: name.into(),
            func: Rc::new(f),
        }))
    }

    pub fn new_module(name: impl Into<String>, exports: Vec<(String, Value)>) -> Self {
        Value::Module {
            name: name.into(),
            exports: Rc::new(RefCell::new(exports)),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Bool(_) => "bool",
            Value::Ghost => "ghost",
            Value::Str(_) => "str",
            Value::List(_) => "list",
            Value::Map(_) => "map",
            Value::Range { .. } => "range",
            Value::Closure(_) | Value::NativeFn(_) | Value::BoundMethod { .. } => "fn",
            Value::Blueprint(_) => "blueprint",
            Value::Instance(_) => "instance",
            Value::Module { .. } => "module",
            Value::Task(_) => "task",
            Value::Channel(_) => "channel",
            Value::Error { .. } => "error",
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Ghost => false,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0 && !f.is_nan(),
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Map(m) => !m.borrow().is_empty(),
            _ => true,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Ghost, Value::Ghost) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Int(a), Value::Float(b)) => (*a as f64) == *b,
            (Value::Float(a), Value::Int(b)) => *a == (*b as f64),
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let ab = a.borrow();
                let bb = b.borrow();
                if ab.len() != bb.len() {
                    return false;
                }
                ab.iter().zip(bb.iter()).all(|(x, y)| x.equals(y))
            }
            (Value::Map(a), Value::Map(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let ab = a.borrow();
                let bb = b.borrow();
                if ab.len() != bb.len() {
                    return false;
                }
                ab.iter().all(|(k, v)| {
                    bb.iter().find(|(k2, _)| k2 == k).map_or(false, |(_, v2)| v.equals(v2))
                })
            }
            (Value::Range { start: s1, end: e1, inclusive: i1 }, Value::Range { start: s2, end: e2, inclusive: i2 }) => {
                s1 == s2 && e1 == e2 && i1 == i2
            }
            (Value::Closure(a), Value::Closure(b)) => Rc::ptr_eq(a, b),
            (Value::NativeFn(a), Value::NativeFn(b)) => Rc::ptr_eq(a, b),
            (Value::Blueprint(a), Value::Blueprint(b)) => Rc::ptr_eq(a, b),
            (Value::Instance(a), Value::Instance(b)) => Rc::ptr_eq(a, b),
            (Value::Error { message: m1, kind: k1, .. }, Value::Error { message: m2, kind: k2, .. }) => {
                m1 == m2 && k1 == k2
            }
            _ => false,
        }
    }

    pub fn display_str(&self) -> String {
        match self {
            Value::Int(i) => i.to_string(),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.is_finite() {
                    format!("{f}")
                } else {
                    f.to_string()
                }
            }
            Value::Bool(true) => "nocap".to_string(),
            Value::Bool(false) => "cap".to_string(),
            Value::Ghost => "ghost".to_string(),
            Value::Str(s) => s.clone(),
            Value::List(l) => {
                let parts: Vec<String> = l.borrow().iter().map(|v| v.repr_str()).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Map(m) => {
                let parts: Vec<String> = m
                    .borrow()
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.repr_str()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
            Value::Range { start, end, inclusive } => {
                if *inclusive {
                    format!("{start}..={end}")
                } else {
                    format!("{start}..{end}")
                }
            }
            Value::Closure(c) => format!("<cook {}>", c.proto.name),
            Value::NativeFn(n) => format!("<native {}>", n.name),
            Value::Blueprint(b) => format!("<blueprint {}>", b.name),
            Value::Instance(inst) => {
                let inst = inst.borrow();
                let fields: Vec<String> = inst
                    .fields
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.repr_str()))
                    .collect();
                format!("{} {{ {} }}", inst.blueprint.name, fields.join(", "))
            }
            Value::BoundMethod { method, .. } => method.display_str(),
            Value::Module { name, .. } => format!("<module {name}>"),
            Value::Task(_) => "<task>".to_string(),
            Value::Channel(_) => "<channel>".to_string(),
            Value::Error { kind, message, .. } => format!("{kind}: {message}"),
        }
    }

    pub fn repr_str(&self) -> String {
        match self {
            Value::Str(s) => format!("{s:?}"),
            _ => self.display_str(),
        }
    }

    pub fn deep_clone(&self) -> Value {
        match self {
            Value::List(l) => Value::new_list(l.borrow().iter().map(|v| v.deep_clone()).collect()),
            Value::Map(m) => Value::new_map(m.borrow().iter().map(|(k, v)| (k.clone(), v.deep_clone())).collect()),
            other => other.clone(),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.repr_str())
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display_str())
    }
}

pub fn map_get(entries: &[(String, Value)], key: &str) -> Option<Value> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

pub fn map_set(entries: &mut Vec<(String, Value)>, key: String, val: Value) {
    if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == &key) {
        *existing = val;
    } else {
        entries.push((key, val));
    }
}
