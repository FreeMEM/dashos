//! Checks a file system and says what is wrong with it (FS8).

use std::{env, fs, process, thread, time::Duration};

use dashfs::bad::{self, Plan};
use dashfs::check::{self, Options, Problem, Report};
use dashfs::repair;
use dashfs::{DiskFile, FileSystem};

/// Where nodes that no directory leads to are put, under the root.
const LOST: &str = "Perdidos";

fn usage() -> ! {
    eprintln!("dashfs-fsck [--data] [--repair] DISK");
    eprintln!("dashfs-fsck --bad-sectors | --give-up=PLAN DISK");
    eprintln!("  --data    read every record of data too, to check its checksum");
    eprintln!(
        "  --repair  repair what can be repaired, in one transaction (nodes in no directory go to /{LOST})"
    );
    eprintln!("  --bad-sectors   look for sectors that the disk never gives back and say what would be lost without them");
    eprintln!("  --give-up=PLAN  repair without them, if what is lost is still what --bad-sectors said (its number)");
    process::exit(2);
}

fn print(report: &Report) {
    println!(
        "{} nodes, {} directories; blocks: {} used, {} free, {} in all",
        report.nodes, report.dirs, report.used, report.free, report.total
    );
    for problem in &report.problems {
        match place(report, problem) {
            Some(place) => println!("{place}: {problem}"),
            None => println!("{problem}"),
        }
    }
    if report.is_clean() {
        println!("no problems");
    } else {
        println!("{} problems", report.problems.len());
    }
}

/// How many times more a sector that fails is read, and how long after.
const TRIES: u32 = 3;
const WAIT: Duration = Duration::from_secs(1);

/// What is lost without the sectors that fail, before (`done` is false) or after giving them up.
fn print_plan(plan: &Plan, done: bool) {
    if plan.clean && plan.bad.is_empty() {
        println!("every sector answers, and there are no problems");
        return;
    }
    for (start, count) in &plan.bad {
        println!("does not answer: block {start} ({count})");
    }
    print!("{}", plan.text().replace("\t\t", " ").replace('\t', " "));
    println!("{} losses, {} nodes to /{LOST}", plan.losses.len(), plan.moved);
    for problem in &plan.left {
        println!("cannot be repaired: {problem}");
    }
    if !done {
        println!("nothing has been changed; to repair and lose that: --give-up={}", plan.number());
    }
}

/// Where a problem is, as a path when a directory leads to it.
fn place(report: &Report, problem: &Problem) -> Option<String> {
    let id = match problem {
        Problem::Entry { dir, name, .. } => {
            let dir = report.path(*dir)?;
            let sep = if dir.ends_with('/') { "" } else { "/" };
            return Some(format!("{dir}{sep}{name}"));
        }
        Problem::NodeUnreadable { id }
        | Problem::NodeBad { id, .. }
        | Problem::Attributes { id }
        | Problem::Data { id }
        | Problem::DirBlock { id }
        | Problem::DirIndex { id }
        | Problem::Links { id, .. }
        | Problem::Blocks { id, .. }
        | Problem::DirTwice { id }
        | Problem::Released { id } => *id,
        _ => return None,
    };
    report.path(id)
}

fn main() {
    env_logger::init();
    let mut opts = Options::default();
    let mut fix = false;
    let mut path = None;
    // `Some(None)`, just look.
    let mut give_up: Option<Option<u32>> = None;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--data" => opts.data = true,
            "--repair" => fix = true,
            "--bad-sectors" => give_up = Some(None),
            _ if arg.starts_with("--give-up=") => match arg["--give-up=".len()..].parse() {
                Ok(number) => give_up = Some(Some(number)),
                Err(_) => usage(),
            },
            _ if arg.starts_with('-') || path.is_some() => usage(),
            _ => path = Some(arg),
        }
    }
    let Some(path) = path else { usage() };
    if give_up.is_some() && (fix || opts.data) {
        usage();
    }

    let write = fix || give_up.is_some_and(|number| number.is_some());
    let disk = match fs::OpenOptions::new().read(true).write(write).open(&path) {
        Ok(file) => DiskFile::from(file),
        Err(err) => {
            eprintln!("dashfs-fsck: cannot open {path}: {err}");
            process::exit(2);
        }
    };
    let (mut fs, allocator_read) = match FileSystem::open_to_check(disk, None, None) {
        Ok(x) => x,
        Err(err) => {
            eprintln!("dashfs-fsck: no file system found on {path}: {err}");
            process::exit(2);
        }
    };
    if let Some(number) = give_up {
        if !allocator_read {
            eprintln!("dashfs-fsck: the list of free blocks cannot be read: this cannot be repaired");
            process::exit(2);
        }
        let wait = || thread::sleep(WAIT);
        let plan = match number {
            None => bad::look(&mut fs, TRIES, wait, LOST),
            Some(number) => bad::give_up(&mut fs, TRIES, wait, LOST, number),
        };
        match plan {
            Ok(plan) => {
                print_plan(&plan, number.is_some());
                if !plan.left.is_empty() || number.is_none() && !(plan.clean && plan.bad.is_empty()) {
                    process::exit(1);
                }
            }
            Err(err) => {
                eprintln!("dashfs-fsck: nothing is repaired, the disk is as it was: {err}");
                if err.errno == syscall::error::EAGAIN {
                    eprintln!("dashfs-fsck: that is not the plan any more, look again with --bad-sectors");
                }
                process::exit(2);
            }
        }
        return;
    }
    if fix {
        match repair::repair(&mut fs, opts, allocator_read, LOST) {
            Ok((before, None)) => {
                print(&before);
                if !before.is_clean() {
                    println!("nothing has been changed");
                    process::exit(1);
                }
            }
            Ok((before, Some(after))) => {
                print(&before);
                println!("repaired; left:");
                print(&after);
                if !after.is_clean() {
                    process::exit(1);
                }
            }
            Err(err) => {
                eprintln!("dashfs-fsck: repair failed, the disk is as it was: {err}");
                process::exit(2);
            }
        }
        return;
    }
    let report = match fs.tx(|tx| check::check(tx, opts, allocator_read)) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("dashfs-fsck: check failed: {err}");
            process::exit(2);
        }
    };
    print(&report);
    if !report.is_clean() {
        process::exit(1);
    }
}
