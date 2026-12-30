// Exercise the Windows reader on the host with the same serde dependency.
#[path = "../../../vodka/asi/src/gallery.rs"]
mod gallery;

use std::{env, fs, process::Command};

#[test]
fn gallery_uses_the_selected_title_storage() {
    // Run the reader in a child so profile variables cannot leak to other tests.
    if let Some(path) = env::var_os("IFRUIT_GALLERY_FIXTURE") {
        check_profiles(std::path::PathBuf::from(path));
        return;
    }
    let root = env::temp_dir().join(format!("ifruit-gallery-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for dir in ["custom", "portable/data", "local/larp/data"] {
        let storage = root.join(dir).join("7952987A/storage");
        fs::create_dir_all(&storage).unwrap();
        let mut record = vec![0; 1024];
        record[100..103].copy_from_slice(&[0xff, 0xd8, 0xff]);
        record[200..202].copy_from_slice(&[0xff, 0xd9]);
        fs::write(storage.join("GA411_23"), &record).unwrap();
        fs::write(storage.join("GA811_23"), &record).unwrap();
        fs::write(storage.join("other"), &record).unwrap();
    }
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", "gallery_uses_the_selected_title_storage"])
        .env_remove("IFRUIT_SAVES_DIR")
        .env("LARP_DATA_DIR", root.join("custom"))
        .env("LOCALAPPDATA", root.join("local"))
        .env("IFRUIT_GALLERY_FIXTURE", &root)
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}

fn check_profiles(root: std::path::PathBuf) {
    let roots = |data, portable: bool| {
        gallery::profile_roots(
            data,
            portable.then(|| root.join("portable")).as_deref(),
            Some(root.join("local")),
        )
    };
    for (data, portable, folder) in [
        (Some(root.join("custom")), true, "custom"),
        (None, true, "portable/data"),
        (None, false, "local/larp/data"),
        (Some(root.join("empty")), true, "empty"),
    ] {
        assert_eq!(
            roots(data, portable),
            [root.join(folder).join("7952987A/storage")]
        );
    }
    let photos = gallery::api_list();
    assert_eq!(photos.len(), 2);
    for item in photos {
        assert_eq!(item.size, 1024);
        assert_eq!(gallery::api_read_jpeg(&item.name).unwrap().len(), 102);
    }
    assert!(gallery::api_read_jpeg("../other").is_none());
}
