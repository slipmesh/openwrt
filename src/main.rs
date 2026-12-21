mod cli;
mod plan;
mod run;
mod slipmesh;
mod ssh;
#[cfg(test)]
mod test_support;
mod uci;

use clap::Parser;

fn style_of(line: &str) -> anstyle::Style {
    match line.as_bytes().first() {
        Some(b'+') => anstyle::AnsiColor::Green.on_default(),
        Some(b'-') => anstyle::AnsiColor::Red.on_default(),
        Some(b'~') => anstyle::AnsiColor::Yellow.on_default(),
        _ => anstyle::Style::new(),
    }
}

fn main() -> std::process::ExitCode {
    sliplib_runtime::init_tracing();

    let args = cli::Cli::parse();

    match run::run(&args) {
        Ok(plan) => {
            if args.diff {
                for line in plan.diff_lines() {
                    let style = style_of(&line);
                    anstream::println!("{style}{line}{style:#}");
                }
            }
            tracing::info!(
                added = plan.add.len(),
                updated = plan.update.len(),
                removed = plan.remove.len(),
                check = args.check,
                "converge complete"
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = format!("{e:#}"), "openwrt failed");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_line_is_coloured_by_its_first_character() {
        use anstyle::{AnsiColor, Style};
        assert_eq!(style_of("+ network.mesh_a"), AnsiColor::Green.on_default());
        assert_eq!(style_of("~ network.mesh_a"), AnsiColor::Yellow.on_default());
        assert_eq!(style_of("- network.mesh_a"), AnsiColor::Red.on_default());
        assert_eq!(style_of("not a diff line"), Style::new());
        assert_eq!(style_of(""), Style::new());
    }
}
