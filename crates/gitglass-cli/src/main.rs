fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().unwrap_or_else(|| "gui".into());
    if mode == "--version" || mode == "-V" {
        println!("GitGlass {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if mode == "--help" || mode == "-h" {
        println!("gitglass [gui|tui] [directory]");
        return Ok(());
    }
    let path = args
        .next()
        .map(std::path::PathBuf::from)
        .unwrap_or(std::env::current_dir()?);
    if !path.is_dir() {
        return Err("Expected directory".into());
    }
    if mode == "gui" {
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .init();
        gitglass_gui::run(path)?
    } else if mode == "tui" {
        gitglass_tui::run(path)?
    } else {
        return Err("gitglass [gui|tui] [directory]".into());
    }
    Ok(())
}
