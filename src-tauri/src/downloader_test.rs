use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
pub struct TestStruct {
    pub id: String,
}

fn main() {
    println!("Test file for compilation check");
}