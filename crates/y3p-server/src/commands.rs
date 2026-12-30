//! The command line.

use std::io::{BufRead, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderValue, uri::Authority};
use tokio::net::TcpListener;

use crate::config::{MOST, NAMED};
use crate::data::{Folder, is_database, make};
use crate::store::Restore;
use crate::values::Id;
use crate::{App, Env, Error, Limits, Network, Store, System, log, serve};

const USAGE: &str = "\
usage: y3p-server <command> --data <folder>
       y3p-server --version

serve                    answers requests, on 127.0.0.1:8420 if nothing else is said
    --listen <address:port>
    --proxy <address or network>
                         a proxy in front of the server, whose X-Forwarded-For is believed.
                         Can be there more than once
    --origins <list>     web apps, separated by commas. Default https://web.y3p.app, none for no web apps
    --log-ids            the log also has the first 4 characters of the ids of the vault and
                         device of each request
invite                   makes a code for a new person
people                   shows everybody with their vaults and devices. Times are in UTC
limit                    shows all limits
limit <name> <number>    changes one limit on the next restart. Use `default` instead
                         of a number to restore the built-in value
device-code <vault>      makes a code for one more device of a vault
    --device <id>        only the device with this id can use it
    --end-all            first ends the access of all devices of the vault
count-together <vault>   lets a vault that counts apart count with the others of its person again
remove-vault <vault>     deletes a vault
remove-person <number>   deletes a person with all vaults
backup <file>            writes a copy of everything to a new file
restore <file>           replaces everything by a backup. The server must be stopped
health                   says whether the server answers, at the address of --listen

All but `restore` also work while the server runs.
--data can be left out if Y3P_DATA has the folder.
--yes answers the question that is asked before something is removed or replaced.
The exit code is 0 if it was done, 1 if not, and 2 if the command is wrong.";

/// The question goes on with this. Whoever is removed must not be able to stop it by saving.
const DELETED: &str = "All of it is deleted for ever, also what is saved until you answer.";

enum Failure {
    /// The command itself is wrong.
    Wrong(String),
    Problem(String),
}

impl From<String> for Failure {
    fn from(text: String) -> Self {
        Self::Problem(text)
    }
}

type Done = Result<(), Failure>;

fn usage() -> Failure {
    Failure::Wrong(USAGE.to_owned())
}

/// Each command with the number of its words, and its options beside `--data`.
const COMMANDS: &[(&str, &[usize], &[&str])] = &[
    (
        "serve",
        &[0],
        &["--listen", "--proxy", "--origins", "--log-ids"],
    ),
    ("invite", &[0], &[]),
    ("people", &[0], &[]),
    ("limit", &[0, 2], &[]),
    ("device-code", &[1], &["--device", "--end-all", "--yes"]),
    ("count-together", &[1], &[]),
    ("remove-vault", &[1], &["--yes"]),
    ("remove-person", &[1], &["--yes"]),
    ("backup", &[1], &[]),
    ("restore", &[1], &["--yes"]),
    ("health", &[0], &["--listen"]),
];

#[derive(Default)]
struct Options {
    command: String,
    words: Vec<String>,
    data: Option<PathBuf>,
    listen: Option<String>,
    proxies: Vec<Network>,
    origins: Option<Vec<HeaderValue>>,
    device: Option<String>,
    end_all: bool,
    log_ids: bool,
    yes: bool,
}

fn origin(text: &str) -> Option<HeaderValue> {
    let (scheme, host) = text.split_once("://")?;
    let authority = host.parse::<Authority>().ok()?;
    if !matches!(scheme, "http" | "https")
        || host.contains(['@', '*'])
        || authority.host().is_empty()
        || (authority.host() != host && authority.port_u16().is_none())
    {
        return None;
    }
    HeaderValue::from_str(text).ok()
}

impl Options {
    fn read(mut arguments: impl Iterator<Item = String>) -> Option<Self> {
        let mut options = Self {
            command: arguments.next()?,
            ..Self::default()
        };
        let mut commands = COMMANDS.iter();
        let (_, words, allowed) = commands.find(|(name, ..)| *name == options.command)?;
        while let Some(name) = arguments.next() {
            if !name.starts_with("--") {
                options.words.push(name);
                continue;
            }
            if name != "--data" && !allowed.contains(&name.as_str()) {
                return None;
            }
            let mut value = || arguments.next();
            match name.as_str() {
                "--data" if options.data.is_none() => options.data = Some(value()?.into()),
                "--listen" if options.listen.is_none() => options.listen = Some(value()?),
                "--origins" if options.origins.is_none() => {
                    let list = value()?;
                    options.origins = Some(if list == "none" {
                        Vec::new()
                    } else {
                        list.split(',').map(origin).collect::<Option<_>>()?
                    });
                }
                "--proxy" => options.proxies.push(Network::parse(&value()?)?),
                "--device" if options.device.is_none() => options.device = Some(value()?),
                "--end-all" => options.end_all = true,
                "--log-ids" => options.log_ids = true,
                "--yes" => options.yes = true,
                _ => return None,
            }
        }
        if options.data.is_none() {
            options.data = std::env::var_os("Y3P_DATA").map(PathBuf::from);
        }
        words.contains(&options.words.len()).then_some(options)
    }

    fn listen(&self) -> &str {
        self.listen.as_deref().unwrap_or("127.0.0.1:8420")
    }

    /// The only word of a command.
    fn word(&self) -> &str {
        self.words.first().map_or("", String::as_str)
    }

    /// Asks before something is removed or replaced.
    fn ask(&self, about: &str) -> Done {
        if self.yes {
            return Ok(());
        }
        let mut answer = String::new();
        let asked = write!(std::io::stderr(), "{about}\nType yes to go on: ")
            .and_then(|()| std::io::stdin().lock().read_line(&mut answer));
        if asked.is_ok() && answer.trim() == "yes" {
            Ok(())
        } else {
            Err(Failure::Problem("nothing was changed".to_owned()))
        }
    }
}

/// Does what the arguments of this process say.
pub fn run() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1).peekable();
    let help = ["help", "--help", "-h"];
    let result = if arguments
        .peek()
        .is_some_and(|word| help.iter().any(|help| word == help))
    {
        say(USAGE)
    } else if arguments.peek().is_some_and(|word| word == "--version") {
        say(concat!("y3p-server ", env!("CARGO_PKG_VERSION")))
    } else {
        let arguments: Result<Vec<String>, _> = arguments.map(|word| word.into_string()).collect();
        arguments
            .ok()
            .and_then(|arguments| Options::read(arguments.into_iter()))
            .ok_or_else(usage)
            .and_then(|options| options.run())
    };
    let code = match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Problem(problem)) => {
            log::problem(&problem);
            ExitCode::FAILURE
        }
        Err(Failure::Wrong(problem)) => {
            log::problem(&problem);
            ExitCode::from(2)
        }
    };
    log::finish();
    code
}

impl Options {
    fn run(&self) -> Done {
        if self.command == "health" {
            return health(self.listen());
        }
        let path = self.data.as_deref().ok_or_else(usage)?;
        if self.command == "restore" {
            return self.restore(path);
        }

        let makes = ["serve", "invite"].contains(&self.command.as_str());
        let (_folder, mut store) = open(path, makes)?;
        match self.command.as_str() {
            "serve" => self.serve(store),
            "invite" => {
                let (code, _) = store.invite().map_err(why)?;
                say(&code)?;
                log::problem("This code works once, and for 7 days.");
                Ok(())
            }
            "people" => {
                let people = store.people().map_err(why)?;
                say(if people.is_empty() {
                    "nobody yet: make a code with `invite`"
                } else {
                    &people
                })
            }
            "limit" => self.limit(&mut store),
            "device-code" => self.device_code(&mut store),
            "count-together" => {
                let changed = store.count_together(id(self.word())?).map_err(why)?;
                say(if changed {
                    "this vault counts with the others of its person again"
                } else {
                    "this vault does not count apart: nothing was changed"
                })
            }
            "remove-vault" => {
                let vault = id(self.word())?;
                let about = store.about_vault(vault).map_err(why)?;
                self.ask(&format!("{}. {DELETED}", about.text))?;
                store.remove_vault(vault, &about).map_err(why)?;
                say("the vault was deleted")
            }
            "remove-person" => {
                let person = self.word().parse();
                let person = person.map_err(|_| wrong("a person is a number of `people`"))?;
                let about = store.about_person(person).map_err(why)?;
                self.ask(&format!("{}. {DELETED}", about.text))?;
                store.remove_person(person, &about).map_err(why)?;
                say("the person was deleted")
            }
            "backup" => {
                let file = absolute(self.word())?;
                let contents = store.backup(&file)?;
                say(&format!("{} has {contents}", file.display()))
            }
            _ => Err(usage()),
        }
    }

    fn limit(&self, store: &mut Store) -> Done {
        let [name, value] = self.words.as_slice() else {
            let first = Limits::default();
            let lines: Vec<String> = NAMED
                .iter()
                .map(|named| {
                    let (now, first) = (named.get(&store.limits), named.get(&first));
                    let changed = if now == first {
                        String::new()
                    } else {
                        format!(" (default {first})")
                    };
                    format!("{:17}{now:>8}  {}{changed}", named.name, named.about)
                })
                .collect();
            return say(&lines.join("\n"));
        };
        let named = NAMED.iter().find(|named| named.name == name);
        let named = named.ok_or_else(|| wrong("no such limit: `limit` shows all names"))?;
        let value = if value == "default" {
            None
        } else {
            let value = value.parse().ok().filter(|value| named.allows(*value));
            let problem = || wrong(&format!("this is a number from {} to {MOST}", named.least));
            Some(value.ok_or_else(problem)?)
        };
        store.set_limit(named, value).map_err(why)?;
        say("saved. It counts after the next start of the server")
    }

    fn device_code(&self, store: &mut Store) -> Done {
        let vault = id(self.word())?;
        let device = self.device.as_deref().map(id).transpose()?;
        let shown = if self.end_all {
            let about = store.about_vault(vault).map_err(why)?;
            self.ask(&format!(
                "{}. The access of all of them ends, also that of honest ones. The files \
                 stay, and every device needs a code and a new id.",
                about.text
            ))?;
            Some(about)
        } else {
            None
        };
        let code =
            store
                .device_code(vault, device, shown.as_ref())
                .map_err(|error| match error {
                    Error::Taken => Failure::Problem(
                        "no code was made and nothing was changed: this device has access, or \
                     somebody else ended it. Then it needs a new id"
                            .to_owned(),
                    ),
                    error => why(error),
                })?;
        let Some(code) = code else {
            return say("the vault had no file, so it went with its last device. Make an invite");
        };
        say(&code)?;
        log::problem("This code works once, and for 10 minutes. It ends the one before.");
        Ok(())
    }

    fn restore(&self, path: &Path) -> Done {
        let file = absolute(self.word())?;
        let folder = Folder::open(path, true, true)?;
        folder.has_database()?;
        let restore = Restore::prepare(folder.database(), &file, &System)?;
        if restore.replaces() && !self.yes {
            self.ask(&restore.about)?;
        } else {
            say(&restore.about)?;
        }
        let old = restore.finish(System.now())?;
        say(&if let Some(old) = old {
            format!(
                "Restored. What was there before is kept under names that begin with {}: \
                 delete it when nobody needs it any more",
                old.display()
            )
        } else {
            "Restored".to_owned()
        })
    }

    fn serve(&self, store: Store) -> Done {
        let mut app = App::new(store, self.proxies.clone());
        if let Some(origins) = &self.origins {
            app.origins.clone_from(origins);
        }
        app.logs_ids = self.log_ids;
        let app = Arc::new(app);
        let runtime = tokio::runtime::Runtime::new()
            .map_err(|error| format!("cannot start: {}", error.kind()))?;
        runtime.block_on(async {
            let listen = self.listen();
            let listener = TcpListener::bind(listen)
                .await
                .map_err(|error| format!("cannot listen on {listen}: {}", error.kind()))?;
            if let Ok(address) = listener.local_addr() {
                log::problem(&format!("listening on {address}"));
            }
            serve(listener, app, stop()).await;
            Ok(())
        })
    }
}

/// Opens the data for the server or a command beside it. If the database is
/// missing, only `makes` allows its creation.
pub(crate) fn open(path: &Path, makes: bool) -> Result<(Folder, Store), String> {
    let folder = Folder::open(path, makes, false)?;
    let database = folder.database();
    let is_there = folder.has_database()?;
    // Also of an empty file, which a new database is at first
    let size = std::fs::metadata(&database).map_or(0, |about| about.len());
    let log = folder.log();
    if size == 0 && log.symlink_metadata().is_ok() {
        return Err(format!(
            "the database is gone, but {} is there with its last changes: `restore` a backup",
            log.display()
        ));
    }
    if is_there {
        if size > 0 && !is_database(&database).unwrap_or(false) {
            return Err(format!(
                "{} is no database, or a `restore` was cut off: run that again",
                database.display()
            ));
        }
    } else if makes {
        // Another process can be faster.
        let _ = make(&database);
    } else {
        return Err(format!("there is no database in {}", path.display()));
    }
    let store = Store::open(&database, Arc::new(System), Limits::default());
    let store = store.map_err(|_| "the database cannot be used".to_owned())?;
    Ok((folder, store))
}

/// Unlike the log, this loses nothing and waits for whoever reads it.
fn say(text: &str) -> Done {
    let mut output = std::io::stdout().lock();
    writeln!(output, "{text}")
        .and_then(|()| output.flush())
        .map_err(|error| Failure::Problem(format!("cannot write the answer: {}", error.kind())))
}

fn wrong(text: &str) -> Failure {
    Failure::Wrong(text.to_owned())
}

fn why(error: Error) -> Failure {
    Failure::Problem(
        match error {
            Error::NotFound => "there is none with this name: `people` shows all",
            Error::Changed(_) => "it is not as it was shown any more: nothing was changed",
            _ => "nothing was changed: the database cannot be used",
        }
        .to_owned(),
    )
}

fn id<const N: usize>(text: &str) -> Result<Id<N>, Failure> {
    let digits = N.saturating_mul(2);
    Id::parse(text).ok_or_else(|| {
        wrong(&format!(
            "an id has {digits} of the digits 0-9 and a-f: `people` shows them"
        ))
    })
}

fn absolute(file: &str) -> Result<PathBuf, Failure> {
    std::path::absolute(file).map_err(|_| wrong("this is no name of a file"))
}

/// Asks the server at this address who it is.
fn health(address: &str) -> Done {
    const PATIENCE: Duration = Duration::from_secs(5);
    let ask = || -> std::io::Result<String> {
        let address = address.to_socket_addrs()?.next();
        let address = address.ok_or(std::io::ErrorKind::NotFound)?;
        let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.write_all(b"GET /v1/info HTTP/1.1\r\nHost: localhost\r\n\r\n")?;
        let mut answer = String::new();
        stream.take(4096).read_to_string(&mut answer)?;
        Ok(answer)
    };
    match ask() {
        Ok(answer) if answer.starts_with("HTTP/1.1 200 ") && answer.contains("\"y3p\"") => {
            say("the server answers")
        }
        Ok(_) => Err(Failure::Problem("something else answers".to_owned())),
        Err(error) => {
            let problem = format!("the server does not answer: {}", error.kind());
            Err(problem.into())
        }
    }
}

/// Ends when the system or a person at the keyboard says that the server has to stop.
async fn stop() {
    let keyboard = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut system) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = keyboard => {}
                _ = system.recv() => {}
            }
            return;
        }
    }
    let _ = keyboard.await;
}

#[cfg(test)]
mod tests {
    use super::Options;

    #[test]
    fn origins_are_sites() {
        let options =
            |list: &str| Options::read(["serve", "--origins", list].into_iter().map(str::to_owned));
        assert!(options("http://[::1]:8080").is_some());
        for bad in [
            "",
            "*",
            "null",
            "https://*.example",
            "https://a/",
            "https://a:65536",
            "https://a@b",
            "https://a,none",
        ] {
            assert!(options(bad).is_none(), "{bad}");
        }
    }
}
