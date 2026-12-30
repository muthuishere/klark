use super::projection::ParseError;
use super::workspace_bindings::{command, LEAVES};
use crate::api::schema::{Method, Request, WorkspaceNewFolderParams};

pub(super) fn run_workspace_command(args: &[String]) -> std::io::Result<i32> {
    let print_commands = || eprintln!("{}", super::projection::group_commands(&command()));
    let Some(subcommand) = args.first().map(String::as_str) else {
        print_commands();
        return Ok(2);
    };
    if matches!(subcommand, "help" | "--help" | "-h") {
        print_commands();
        return Ok(0);
    }
    let Some(leaf) = LEAVES.iter().find(|leaf| leaf.name == subcommand) else {
        print_commands();
        return Ok(2);
    };
    let parsed = if leaf.name == "create" {
        split_new_folder(&args[1..]).and_then(|(folder, rest)| {
            let request = leaf.request(&rest)?;
            match folder {
                Some(folder) => in_new_folder(request, &folder),
                None => Ok(request),
            }
        })
    } else {
        leaf.request(&args[1..])
    };
    let request = match parsed {
        Ok(request) => request,
        Err(ParseError::Usage(message)) => {
            eprintln!("{message}");
            return Ok(2);
        }
        Err(ParseError::Io(error)) => return Err(error),
        Err(ParseError::Clap(error)) => return super::print_clap_error(&error),
    };
    if leaf.quiet {
        super::send_ok_request(request.method)
    } else {
        super::print_response(&super::send_request(&request)?)
    }
}

/// Splits `--new-folder PATH` and `--new-folder=PATH` off the create args.
fn split_new_folder(args: &[String]) -> Result<(Option<String>, Vec<String>), ParseError> {
    let mut folder = None;
    let mut rest = Vec::with_capacity(args.len());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--new-folder" {
            let path = iter
                .next()
                .ok_or_else(|| ParseError::Usage("--new-folder requires a PATH".into()))?;
            folder = Some(path.clone());
        } else if let Some(path) = arg.strip_prefix("--new-folder=") {
            folder = Some(path.to_owned());
        } else {
            rest.push(arg.clone());
        }
    }
    Ok((folder, rest))
}

/// The create request, asking for the workspace in a folder klark makes.
fn in_new_folder(request: Request, folder: &str) -> Result<Request, ParseError> {
    let Method::WorkspaceCreate(params) = request.method else {
        return Ok(request);
    };
    if params.cwd.is_some() {
        return Err(ParseError::Usage(
            "give --cwd or --new-folder, not both".into(),
        ));
    }
    Ok(Request {
        id: request.id,
        method: Method::WorkspaceCreateInNewFolder(WorkspaceNewFolderParams {
            path: super::worktree::normalize_path_arg(folder).map_err(ParseError::Io)?,
            focus: params.focus,
            label: params.label,
            env: params.env,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn new_folder_selects_its_own_method() {
        let (folder, rest) =
            split_new_folder(&args(&["--new-folder", "made", "--label", "x"])).unwrap();
        assert_eq!(rest, args(&["--label", "x"]));
        let create = LEAVES.iter().find(|leaf| leaf.name == "create").unwrap();
        let request = in_new_folder(create.request(&rest).unwrap(), &folder.unwrap()).unwrap();
        let json = serde_json::to_value(request).unwrap();
        assert_eq!(json["method"], "workspace.create_in_new_folder");
        assert_eq!(json["params"]["label"], "x");
        assert!(std::path::Path::new(json["params"]["path"].as_str().unwrap()).is_absolute());

        let request = create.request(&args(&["--cwd", "a"])).unwrap();
        assert!(matches!(
            in_new_folder(request, "b"),
            Err(ParseError::Usage(_))
        ));
        assert!(split_new_folder(&args(&["--new-folder"])).is_err());
    }
}
