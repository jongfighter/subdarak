#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use boxes::Shelf;
use contract::Settings;
use ports::Boxes;

#[test]
fn a_small_card_is_refused_and_a_large_one_is_not() {
    let home = std::env::temp_dir().join(format!("card-test-{}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    let engine = home.join("llama-server");
    let card = |mib: u32| {
        let script = format!("#!/bin/sh\necho '  CUDA0: Card ({mib} MiB, 1 MiB free)'\n");
        fs::write(&engine, script).unwrap();
        fs::set_permissions(&engine, fs::Permissions::from_mode(0o755)).unwrap();
    };
    card(4096);
    let mut shelf = Shelf::new(&home).unwrap();
    shelf.recheck = Duration::ZERO;
    shelf.set(&Settings {
        engine: Some(home.display().to_string()),
        ..Settings::default()
    });
    let recommended = || {
        let models = shelf.models();
        let names: Vec<_> = models
            .all
            .iter()
            .filter(|model| model.recommended)
            .map(|model| (model.name.clone(), model.fits))
            .collect();
        (models.unfit.is_some(), names)
    };
    let named = |name: &str, fits| (name.to_owned(), fits);
    assert_eq!(
        recommended(),
        (
            true,
            vec![
                named("listen-many", false),
                named("translate-plamo-8b", false)
            ]
        )
    );
    // 안 된다고 나온 동안에는 다시 묻는다.
    std::thread::sleep(Duration::from_millis(10));
    card(24576);
    assert_eq!(
        recommended(),
        (
            false,
            vec![
                named("listen-many", true),
                named("translate-plamo-8b", true)
            ]
        )
    );
    fs::remove_dir_all(home).unwrap();
}
