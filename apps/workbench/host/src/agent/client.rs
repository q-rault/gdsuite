//! `gdsuite-workbench agent …`: what an agent runs, from any shell. It answers with one line
//! of JSON, and ends with a code of `code`.

use super::{Ask, code, link, refused};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const HELP: &str = "\
Travaille avec la personne sur la scène ouverte dans GDSuite Workbench.
Elle doit d’abord choisir « Autoriser un agent local » dans Workbench.

  gdsuite-workbench agent state
  gdsuite-workbench agent scene [NŒUD]
  gdsuite-workbench agent text
  gdsuite-workbench agent apply JSON
  gdsuite-workbench agent propose JSON --why PHRASE
  gdsuite-workbench agent decision [NUMÉRO] [--wait SECONDES]
  gdsuite-workbench agent withdraw

JSON      une liste d’actions, ou - pour la lire sur l’entrée
  [{\"action\": \"create\", \"class\": \"MeshInstance3D\", \"parent\": \".\", \"name\": \"Sol\", \"as\": \"sol\"},
   {\"action\": \"set_property\", \"node\": \"@sol\", \"property\": \"mesh\", \"value\": {\"new\": \"BoxMesh\"}},
   {\"action\": \"set_property\", \"node\": \"@sol\", \"property\": \"mesh›size\", \"value\": [4, 0.5, 4]},
   {\"action\": \"transform\", \"node\": \"@sol\", \"position\": [0, 1, 0], \"rotation\": [0, 45, 0]},
   {\"action\": \"duplicate\", \"nodes\": [\"@sol\"], \"as\": [\"copie\"]},
   {\"action\": \"rename\", \"node\": \"@copie\", \"name\": \"Marche\"},
   {\"action\": \"reparent\", \"node\": \"@copie\", \"parent\": \"@sol\"},
   {\"action\": \"delete\", \"nodes\": [\"@copie\"]}]
Un nœud est un chemin depuis la racine, « . », ou @ et le nom donné par « as ».
Une ressource est {\"new\": CLASSE}, {\"file\": \"res://…\"}, ou null pour vider.

--file F     lit le JSON dans ce fichier : le plus sûr avec PowerShell, qui retire les guillemets
--if V       refuse si la scène n’a plus cette version, donnée par state
--project D  l’éditeur de ce projet, si plusieurs sont ouverts

Codes : 0 fait ou acceptée · 1 refus · 2 commande mal écrite · 3 aucun éditeur
4 la personne est occupée, réessayez · 5 pas encore décidée · 6 proposition périmée";

#[derive(Debug, Default)]
struct Words {
    plain: Vec<String>,
    file: Option<String>,
    why: Option<String>,
    version: Option<String>,
    project: Option<String>,
    wait: Option<u64>,
}

fn sort(words: impl Iterator<Item = String>) -> Result<Words, String> {
    let mut words = words;
    let mut sorted = Words::default();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("Il manque une valeur après {word}."));
        match word.as_str() {
            "--file" => sorted.file = Some(value()?),
            "--why" => sorted.why = Some(value()?),
            "--if" => sorted.version = Some(value()?),
            "--project" => sorted.project = Some(value()?),
            "--wait" => sorted.wait = Some(value()?.parse().map_err(|_| "--wait demande un nombre de secondes.")?),
            option if option.starts_with("--") => return Err(format!("Option inconnue : {option}.")),
            _ => sorted.plain.push(word),
        }
    }
    Ok(sorted)
}

/// The text of a file, as the editors and the shells of Windows write it too.
fn decode(bytes: &[u8]) -> Result<String, String> {
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16(&rest.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect::<Vec<_>>()).ok(),
        [0xEF, 0xBB, 0xBF, rest @ ..] | rest => String::from_utf8(rest.to_vec()).ok(),
    };
    text.ok_or("Le JSON doit être écrit en UTF-8.".into())
}

fn actions(words: &Words, place: usize) -> Result<Value, String> {
    let given = words.plain.get(place);
    let text = match (&words.file, given.map(String::as_str)) {
        (Some(file), None) => decode(&std::fs::read(file).map_err(|error| format!("{file} : {error}"))?)?,
        (None, Some("-")) => {
            let mut bytes = Vec::new();
            std::io::stdin().read_to_end(&mut bytes).map_err(|error| error.to_string())?;
            decode(&bytes)?
        }
        (None, Some(text)) => text.to_owned(),
        _ => return Err("Il faut une liste d’actions, en argument, avec - ou avec --file.".into()),
    };
    serde_json::from_str(&text).map_err(|error| format!("Ce JSON ne se lit pas. {error}"))
}

/// What the words ask.
fn read(words: &Words) -> Result<Ask, String> {
    let ask = match words.plain.first().map(String::as_str) {
        Some("state") => Ask::State,
        Some("scene") => Ask::Scene { node: words.plain.get(1).cloned() },
        Some("text") => Ask::Text,
        Some("apply") => Ask::Apply { actions: actions(words, 1)?, version: words.version.clone() },
        Some("propose") => Ask::Propose { actions: actions(words, 1)?, why: words.why.clone().ok_or("Il faut --why, avec une phrase pour la personne.")?, version: words.version.clone() },
        Some("decision") => Ask::Decision { id: words.plain.get(1).map(|id| id.parse().map_err(|_| "Le numéro d’une proposition est un nombre.")).transpose()? },
        Some("withdraw") => Ask::Withdraw,
        other => return Err(format!("Commande inconnue : {}.", other.unwrap_or("aucune"))),
    };
    let most = match &ask {
        Ask::Scene { .. } | Ask::Decision { .. } => 2,
        Ask::Apply { .. } | Ask::Propose { .. } => 1 + usize::from(words.file.is_none()),
        _ => 1,
    };
    let writes = matches!(ask, Ask::Apply { .. } | Ask::Propose { .. });
    if words.plain.len() > most || !writes && (words.file.is_some() || words.version.is_some()) || words.why.is_some() && !matches!(ask, Ask::Propose { .. }) || words.wait.is_some() && !matches!(ask, Ask::Decision { .. }) {
        return Err("Un argument ne va pas avec cette commande.".into());
    }
    Ok(ask)
}

/// The editor to ask: the only one open, or that of the project.
fn editor(folder: &Path, project: Option<&str>) -> Result<PathBuf, Value> {
    let root = |socket: &PathBuf| link::ask(socket, &Ask::State).ok().and_then(|state| state["project"].as_str().map(str::to_owned));
    let real = |path: &str| std::fs::canonicalize(path).ok();
    let mut open: Vec<_> = link::sockets(folder);
    let mut names = Vec::new();
    if project.is_some() || open.len() > 1 {
        let wanted = project.map(|project| real(project).ok_or_else(|| refused(code::USAGE, format!("{project} n’existe pas.")))).transpose()?;
        open.retain(|socket| {
            let Some(root) = root(socket) else { return false };
            let kept = wanted.as_ref().is_none_or(|wanted| real(&root).as_ref() == Some(wanted));
            names.push(root);
            kept
        });
    }
    match open.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(refused(code::ABSENT, "Aucun Workbench ouvert n’autorise un agent pour ce projet. La personne peut choisir « Autoriser un agent local » dans Workbench.")),
        _ => Err(refused(code::USAGE, format!("Plusieurs éditeurs sont ouverts : choisissez avec --project. {}", names.join(", ")))),
    }
}

fn run_words(words: impl Iterator<Item = String>) -> Value {
    let asked = sort(words).and_then(|words| Ok((read(&words)?, words)));
    let (ask, words) = match asked {
        Ok(asked) => asked,
        Err(error) => return refused(code::USAGE, format!("{error} Aide : gdsuite-workbench agent help")),
    };
    let Some(settings) = crate::projects::support() else { return refused(code::ABSENT, "Dossier de l’utilisateur introuvable.") };
    let folder = match link::folder(&settings) {
        Ok(folder) => folder,
        Err(error) => return refused(code::ABSENT, error),
    };
    let socket = match editor(&folder, words.project.as_deref()) {
        Ok(socket) => socket,
        Err(answer) => return answer,
    };
    let began = Instant::now();
    loop {
        let answer = link::ask(&socket, &ask).unwrap_or_else(|error| refused(code::ABSENT, format!("L’éditeur ne répond plus. {error}")));
        if answer["code"] != code::WAITING || began.elapsed() >= Duration::from_secs(words.wait.unwrap_or(0)) {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub(crate) fn run(words: impl Iterator<Item = String>) -> ! {
    let mut words = words.peekable();
    if words.peek().is_none_or(|word| matches!(word.as_str(), "help" | "--help" | "-h")) {
        println!("{HELP}");
        std::process::exit(code::DONE);
    }
    let mut answer = run_words(words);
    let status = answer.as_object_mut().and_then(|answer| answer.remove("code")).and_then(|code| code.as_i64()).unwrap_or(1);
    println!("{answer}");
    std::process::exit(status as i32);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(words: &[&str]) -> Result<Ask, String> {
        sort(words.iter().map(|word| (*word).to_owned())).and_then(|words| read(&words))
    }

    #[test]
    fn reads_the_commands_and_refuses_the_rest() {
        assert!(matches!(asked(&["scene", "Maison"]), Ok(Ask::Scene { node: Some(node) }) if node == "Maison"));
        assert!(matches!(asked(&["propose", "[]", "--why", "Plus clair"]), Ok(Ask::Propose { why, .. }) if why == "Plus clair"));
        assert!(matches!(asked(&["decision", "3", "--wait", "10"]), Ok(Ask::Decision { id: Some(3) })));
        for wrong in [&["run"][..], &[], &["propose", "[]"], &["apply"], &["apply", "{"], &["state", "--why", "x"], &["state", "x"], &["apply", "[]", "--file", "a"], &["text", "--force"], &["decision", "x"], &["scene", "--if"]] {
            assert!(asked(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn helps_with_every_action() {
        let example = &HELP[HELP.find("[{").unwrap()..HELP.rfind("}]").unwrap() + 2];
        let shown: Vec<_> = crate::actions::read(example).unwrap().iter().map(crate::actions::Action::name).collect();
        // Serde names all those it knows when it refuses one.
        let all = crate::actions::read(r#"[{"action": "?"}]"#).unwrap_err();
        let (_, all) = all.split_once("expected one of ").unwrap();
        let missing: Vec<_> = all.split('`').skip(1).step_by(2).filter(|name| !shown.contains(name)).collect();
        assert!(missing.is_empty() && all.contains("`create`"), "the help does not show {missing:?}");
    }

    #[test]
    fn reads_the_files_that_powershell_writes() {
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("[\"é\"]".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode(&wide).unwrap(), "[\"é\"]");
        assert_eq!(decode("\u{FEFF}[]".as_bytes()).unwrap(), "[]");
        assert!(decode(&[0x5B, 0xE9, 0x5D]).is_err());
    }
}
