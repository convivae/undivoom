fn main() {
    let lat: f32 = 31.16;
    let lon: f32 = 121.45;
    println!(
        "f32 as json: {} / {}",
        serde_json::to_string(&lat).unwrap(),
        serde_json::to_string(&lon).unwrap()
    );
    let lat64: f64 = 31.16;
    println!("f64 as json: {}", serde_json::to_string(&lat64).unwrap());
    println!("f32->f64   : {}", lat as f64);
}
