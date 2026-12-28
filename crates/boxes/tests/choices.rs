use std::fs;

use boxes::Shelf;
use contract::Settings;
use ports::Boxes;

#[test]
fn own_files_join_the_choices_and_replace_same_names() {
    let home = std::env::temp_dir().join(format!("choices-test-{}", std::process::id()));
    let own = home.join("boxes");
    fs::create_dir_all(&own).unwrap();
    let tiny = include_str!("../../../boxes/translate-plamo-2b.toml");
    fs::write(own.join("mine.toml"), tiny).unwrap();
    fs::write(
        own.join("translate-plamo-2b.toml"),
        tiny.replace("빠른 번역", "내 번역"),
    )
    .unwrap();
    fs::write(own.join("broken.toml"), "kind = ").unwrap();
    let shelf = Shelf::new(&home).unwrap();
    // 엔진이 없으면 카드를 모른다. 시험하는 PC 의 카드에 기대지 않는다.
    shelf.set(&Settings {
        engine: Some(home.display().to_string()),
        ..Settings::default()
    });
    let all = shelf.models().all;
    let names: Vec<_> = all.iter().map(|model| model.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "listen-cohere",
            "listen-many",
            "mine",
            "translate-9b-q4",
            "translate-9b-q8",
            "translate-plamo-2b",
            "translate-plamo-8b"
        ]
    );
    assert_eq!(all[5].title, "내 번역");
    let using: Vec<_> = all.iter().filter(|model| model.using).collect();
    assert_eq!(using.len(), 2);
    assert_eq!(using[1].name, "translate-plamo-8b");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn whatever_can_be_heard_can_be_translated() {
    let home = std::env::temp_dir().join(format!("languages-test-{}", std::process::id()));
    let shelf = Shelf::new(&home).unwrap();
    // 모든 말을 옮기는 것
    shelf.set(&Settings {
        translate: "translate-9b-q4".to_owned(),
        ..Settings::default()
    });
    let listen = shelf.languages(contract::Kind::Listen);
    assert_eq!(listen, shelf.languages(contract::Kind::Translate));
    assert!(listen.contains(&contract::AUTO.to_owned()) && listen.len() == 31);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_new_folder_takes_the_files_and_keeps_what_it_has() {
    let home = std::env::temp_dir().join(format!("move-test-{}", std::process::id()));
    let (old, new) = (home.join("models"), home.join("other"));
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&new).unwrap();
    let (moved, kept) = (
        "plamo-3-translate-2b.Q8_0.gguf",
        "Index-Translate-9B.Q4_K_M.gguf",
    );
    for name in [moved, kept, "own.txt"] {
        fs::write(old.join(name), "old").unwrap();
    }
    fs::write(new.join(kept), "new").unwrap();
    let shelf = Shelf::new(&home).unwrap();
    shelf.set(&Settings {
        models: Some(new.display().to_string()),
        ..Settings::default()
    });
    shelf.move_models(&Settings::default()).unwrap();
    assert_eq!(fs::read_to_string(new.join(moved)).unwrap(), "old");
    assert_eq!(fs::read_to_string(new.join(kept)).unwrap(), "new");
    assert!(!old.join(moved).exists() && old.join("own.txt").exists());
    fs::remove_dir_all(home).unwrap();
}
