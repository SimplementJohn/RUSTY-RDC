//! Downloads the newest release from GitHub, checks its signature and says how it went. Nothing is installed.

fn main() -> Result<(), updater::Error> {
    let Some(release) = updater::check("0.0.1")? else {
        println!("no release");
        return Ok(());
    };
    let steps = std::cell::Cell::new(0);
    let last = std::cell::Cell::new((0, None));
    let program = updater::download(&release, &|received, total| {
        steps.set(steps.get() + 1);
        last.set((received, total));
    })?;
    println!(
        "{}: {} bytes, {} steps, last {:?}",
        release.version,
        program.len(),
        steps.get(),
        last.get()
    );
    Ok(())
}
