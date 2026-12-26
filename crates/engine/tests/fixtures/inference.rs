fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args[1], "--model");
    assert_eq!(args[3], "--config");
    assert_eq!(args[5], "--input");
    assert_eq!(args[7], "--output");
    assert_eq!(args[9], "--provider");
    println!("PROGRESS 10\nPROGRESS 155\nPROGRESS 95");
    let mut bytes = b"fLaC".to_vec();
    bytes.extend([0; 48]);
    std::fs::write(&args[8], bytes).unwrap();
    println!("DONE fixture");
}
