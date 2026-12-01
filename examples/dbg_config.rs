// Responsibility: Standalone probe loading a JSON config through the toolkit-io seam.
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_io::JsonConfig;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct BarConfig { height: f32, #[serde(default)] label: String }

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _a = ambient_guard(&runtime);
    let dir = std::env::temp_dir().join("rio-dbg-cfg");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");
    let config: JsonConfig<BarConfig> = JsonConfig::open(runtime.clone(), &path, BarConfig { height: 48.0, label: String::new() });
    println!("boot value: {:?}", config.value().get());
    config.set(BarConfig { height: 40.0, label: String::new() }).unwrap();
    std::fs::write(&path, r#"{"height": 64.0, "label": "edited"}"#).unwrap();
    println!("wrote external");
    for i in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(300));
        config.pump();
        println!("poll {i}: {:?}", config.value().get());
        if config.value().get().height == 64.0 { println!("LANDED"); break; }
    }
}
