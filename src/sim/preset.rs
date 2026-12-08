use crate::model::{disk::{Drive, Entry, Partition}, image::{Compression, Image}};
use std::{collections::BTreeMap, sync::Arc};

fn partition(kind: &'static str, id: &'static str, fs: &'static str, label: &'static str,
             size: u32, base_used: u32, paths: &[&str]) -> Partition {
    let mut entries = BTreeMap::new();
    for path in paths {
        for (index, _) in path.match_indices('\\') {
            entries.insert(path[..index].to_owned(), Entry::Directory);
        }
        entries.insert((*path).to_owned(), Entry::File);
    }
    Partition { kind, id, fs, label, size, base_used, entries }
}

fn seed(disk: bool, parts: Vec<Partition>, mb: u32) -> Entry {
    let mut image = Image { disk, parts, compression: Compression::High, spans: vec![], checksum: None };
    image.checksum = Some(image.checksum());
    Entry::Image(Arc::new(image), mb)
}

pub fn drives() -> Vec<Drive> {
    let system = partition("Primary", "07", "NTFS", "SYSTEM", 30720, 12480, &[
        "NTLDR", "BOOT.INI", "WINDOWS\\SYSTEM32\\NTOSKRNL.EXE",
        "WINDOWS\\SYSTEM32\\CONFIG\\SYSTEM", "WINDOWS\\EXPLORER.EXE",
        "PROGRAM FILES\\COMMON FILES\\README.TXT",
    ]);
    let mut data = partition("Logical", "07", "NTFS", "DATA", 30720, 1210, &["DOCUMENTS\\LESSON.TXT"]);
    data.entries.insert("GHOST".into(), Entry::Directory);
    data.entries.insert("GHOST\\WINXP_C.GHO".into(), seed(false, vec![system.clone()], 3000));
    let mut backup = partition("Logical", "07", "NTFS", "BACKUP", 20472, 250, &["README.TXT"]);
    let disk = seed(true, vec![system.clone(), data.clone(), backup.clone()], 1600);
    backup.entries.insert("DISK1_BAK.GHO".into(), disk);
    vec![
        Drive { size: 81920, cylinders: 10443, description: "Virtual IDE Disk 0", parts: vec![system, data, backup] },
        Drive { size: 40960, cylinders: 5221, description: "Virtual IDE Disk 1", parts: vec![
            partition("Primary", "0C", "FAT32", "NEWVOL", 40952, 512, &["README.TXT"]),
        ] },
    ]
}
