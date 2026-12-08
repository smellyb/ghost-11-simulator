use crate::model::{
    disk::{Drive, Entry, Partition, Volume},
    image::{Compression, Image},
    options::Options,
};
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Debug)]
pub struct Location {
    pub volume: Volume,
    pub path: String,
}

#[derive(Clone, Debug)]
pub enum Job {
    Write { at: Location, parts: Vec<Partition>, disk: bool, compression: Compression },
    Disk { target: usize, parts: Vec<Partition>, sizes: Vec<u32> },
    Part { target: Volume, part: Partition },
    CheckImage(Location),
    CheckDisk(usize),
}

pub fn volume(drives: &[Drive], Volume(d, p): Volume) -> &Partition {
    &drives[d].parts[p]
}

pub fn volume_mut(drives: &mut [Drive], Volume(d, p): Volume) -> &mut Partition {
    &mut drives[d].parts[p]
}

pub fn image(drives: &[Drive], at: &Location) -> Result<Arc<Image>> {
    match volume(drives, at.volume).entries.get(&at.path) {
        Some(Entry::Image(image, _)) => Ok(Arc::clone(image)),
        _ => Err("Cannot open image file."),
    }
}

pub fn check_image(drives: &[Drive], at: &Location, opts: &Options) -> Result<()> {
    let image = image(drives, at)?;
    let directory = at.path.rsplit_once('\\').map_or("", |(dir, _)| dir);
    let entries = &volume(drives, at.volume).entries;
    for (name, size) in &image.spans {
        let path = crate::model::disk::child(directory, name);
        if !matches!(entries.get(&path), Some(Entry::Span { owner, mb }) if owner == &at.path && mb == size) {
            return Err("A required image span is missing or invalid.");
        }
    }
    if !opts.ignore_crc && image.checksum.is_some_and(|stored| stored != image.checksum()) {
        return Err("Image file failed CRC check.");
    }
    Ok(())
}

pub fn default_sizes(parts: &[Partition], drive_size: u32) -> Vec<u32> {
    let used: u32 = parts.iter().map(Partition::used).sum();
    let old: u32 = parts.iter().map(|p| p.size).sum();
    let capacity = drive_size.saturating_sub(8);
    if old <= capacity || used >= capacity || old <= used {
        return parts.iter().map(|p| if old <= capacity { p.size } else { p.used().max(1) }).collect();
    }
    parts.iter().map(|p| {
        let available = u64::from(capacity - used);
        let slack = u64::from(p.size - p.used());
        (p.used() + (slack * available / u64::from(old - used)) as u32).max(1)
    }).collect()
}

pub fn validate_sizes(parts: &[Partition], sizes: &[u32], drive_size: u32) -> Result<()> {
    if sizes.len() != parts.len()
        || sizes.iter().zip(parts).any(|(&size, p)| size == 0 || size < p.used())
        || sizes.iter().map(|&size| u64::from(size)).sum::<u64>() > u64::from(drive_size.saturating_sub(8))
    {
        return Err("Insufficient destination drive space.");
    }
    Ok(())
}

fn image_write(partition: &Partition, at: &Location, parts: &[Partition], disk: bool,
               compression: Compression, opts: &Options) -> Result<Partition> {
    let mut next = partition.clone();
    match next.entries.get(&at.path) {
        Some(Entry::Directory | Entry::Span { .. }) => return Err("Invalid image file name."),
        _ => {}
    }
    next.entries.retain(|path, entry| {
        path != &at.path && !matches!(entry, Entry::Span { owner, .. } if owner == &at.path)
    });
    let amount: u32 = parts.iter().map(Partition::used).sum();
    let amount = (u64::from(amount) * u64::from(compression.percent())).div_ceil(100) as u32;
    if amount > next.size.saturating_sub(next.used()) {
        return Err("Insufficient space to create image file.");
    }
    let first = if opts.span { amount.min(opts.span_mb.max(1)) } else { amount };
    let (directory, filename) = at.path.rsplit_once('\\').unwrap_or(("", &at.path));
    let stem = filename.strip_suffix(".GHO").unwrap_or(filename);
    let mut remaining = amount - first;
    let mut spans = Vec::new();
    for index in 1.. {
        if remaining == 0 {
            break;
        }
        let mb = remaining.min(opts.span_mb.max(1));
        let name = if opts.auto_name {
            format!("{}{index:03}.GHS", &stem[..stem.len().min(5)])
        } else {
            format!("{stem}.{index:03}.GHS")
        };
        let path = crate::model::disk::child(directory, &name);
        if next.entries.contains_key(&path) {
            return Err("An image span with that name already exists.");
        }
        next.entries.insert(path, Entry::Span { owner: at.path.clone(), mb });
        spans.push((name, mb));
        remaining -= mb;
    }
    let mut image = Image { disk, parts: parts.to_vec(), spans, compression, checksum: None };
    if opts.verify {
        image.checksum = Some(image.checksum());
    }
    next.entries.insert(at.path.clone(), Entry::Image(Arc::new(image), first));
    Ok(next)
}

impl Job {
    pub fn amount(&self, drives: &[Drive]) -> u32 {
        let parts = match self {
            Self::Write { parts, .. } | Self::Disk { parts, .. } => parts,
            Self::Part { part, .. } => return part.used(),
            Self::CheckImage(at) => return image(drives, at).map_or(0, |image| {
                image.parts.iter().map(Partition::used).sum()
            }),
            Self::CheckDisk(drive) => &drives[*drive].parts,
        };
        parts.iter().map(Partition::used).sum()
    }

    pub fn compression(&self) -> Compression {
        match self {
            Self::Write { compression, .. } => *compression,
            _ => Compression::None,
        }
    }

    pub fn validate(&self, drives: &[Drive], opts: &Options) -> Result<()> {
        match self {
            Self::Write { at, parts, disk, compression } => {
                image_write(volume(drives, at.volume), at, parts, *disk, *compression, opts).map(drop)
            }
            Self::Disk { target, parts, sizes } => validate_sizes(parts, sizes, drives[*target].size),
            Self::Part { target, part } if part.used() > volume(drives, *target).size => {
                Err("Insufficient destination partition size.")
            }
            _ => Ok(()),
        }
    }

    pub fn run(self, drives: &mut [Drive], opts: &Options) -> Result<&'static str> {
        match self {
            Self::Write { at, parts, disk, compression } => {
                let next = image_write(volume(drives, at.volume), &at, &parts, disk, compression, opts)?;
                if opts.verify {
                    let mut staged = drives.to_vec();
                    *volume_mut(&mut staged, at.volume) = next.clone();
                    check_image(&staged, &at, opts)?;
                }
                *volume_mut(drives, at.volume) = next;
                Ok("Image Creation Completed Successfully")
            }
            Self::Disk { target, mut parts, sizes } => {
                validate_sizes(&parts, &sizes, drives[target].size)?;
                for (part, size) in parts.iter_mut().zip(sizes) {
                    part.size = size;
                }
                drives[target].parts = parts;
                Ok("Clone Completed Successfully")
            }
            Self::Part { target, mut part } => {
                let old = volume_mut(drives, target);
                part.kind = old.kind;
                part.size = old.size;
                *old = part;
                Ok("Clone Completed Successfully")
            }
            Self::CheckImage(at) => {
                check_image(drives, &at, opts)?;
                Ok("Image File passed Integrity Check")
            }
            Self::CheckDisk(drive) => {
                let disk = &drives[drive];
                let sizes: Vec<_> = disk.parts.iter().map(|part| part.size).collect();
                validate_sizes(&disk.parts, &sizes, disk.size).map_err(|_| "Disk failed Integrity Check")?;
                Ok("Disk passed Integrity Check")
            }
        }
    }
}
