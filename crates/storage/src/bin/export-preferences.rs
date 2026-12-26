//! Read a disposable 2.x localStorage JSON object from stdin. Emit safe keys only.
use std::io::{self, Read};
fn main() -> echovault_storage::Result<()> {
    let mut input = Vec::new();
    io::stdin().take(1_048_577).read_to_end(&mut input)?;
    if input.len() > 1_048_576 {
        return Err("input too large".into());
    }
    let value: serde_json::Value = serde_json::from_slice(&input)?;
    if !value.is_object() {
        return Err("expected settings object".into());
    }
    println!("{}", echovault_storage::export_preferences(&value));
    Ok(())
}
