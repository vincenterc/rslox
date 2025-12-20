pub type Value = f64;

pub struct ValueArray {
    pub values: Vec<Value>,
}

impl ValueArray {
    pub fn new() -> Self {
        Self { values: Vec::new() }
    }
    
    pub fn write(&mut self, value: Value) {
        self.values.push(value);
    }
}
