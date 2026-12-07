//! Recette LOT-V2-24 : Tauri 2 attend par défaut des clés d'arguments en
//! camelCase (`gmailId`) alors que le front envoie le contrat IPC en
//! snake_case (`gmail_id`). Sans `rename_all = "snake_case"`, toute commande
//! à argument composé échoue dans l'app réelle (« Lire le mail complet »,
//! « Déplacer vers… », brouillons) — invisible aux tests front, qui
//! simulent l'IPC. Ce scan statique empêche toute régression.

#[test]
fn chaque_commande_ipc_accepte_les_arguments_en_snake_case() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ipc/mod.rs"))
        .expect("lecture de src/ipc/mod.rs");
    let commands: Vec<&str> = source
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("#[tauri::command"))
        .collect();
    assert!(!commands.is_empty(), "aucune commande Tauri trouvée");
    for attr in commands {
        assert_eq!(
            attr, r#"#[tauri::command(rename_all = "snake_case")]"#,
            "commande IPC sans rename_all snake_case : {attr}"
        );
    }
}

/// Paramètres injectés par Tauri, jamais transmis par le front.
const INJECTED_TYPES: [&str; 3] = ["AppHandle", "State<", "Window"];

/// `nom de commande → noms d'arguments` déclarés côté Rust (`src/ipc/mod.rs`).
fn rust_command_args(source: &str) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut out = std::collections::BTreeMap::new();
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        if !line.trim().starts_with("#[tauri::command") {
            continue;
        }
        // Signature, éventuellement sur plusieurs lignes, jusqu'à la `)` fermante.
        let mut sig = String::new();
        for l in lines.by_ref() {
            sig.push_str(l);
            sig.push(' ');
            if l.contains(')') && sig.contains("fn ") {
                break;
            }
        }
        let after_fn = &sig[sig.find("fn ").expect("fn") + 3..];
        let name = after_fn[..after_fn.find('(').expect("(")].trim().to_owned();
        let params = &after_fn[after_fn.find('(').unwrap() + 1..after_fn.find(')').unwrap()];
        let args = params
            .split(',')
            .filter_map(|p| p.split_once(':'))
            .filter(|(_, ty)| !INJECTED_TYPES.iter().any(|t| ty.contains(t)))
            .map(|(n, _)| n.trim().to_owned())
            .collect();
        out.insert(name, args);
    }
    out
}

/// `nom de commande → clés d'arguments` envoyées par le front (`src/ipc.ts`).
fn front_invoke_args(source: &str) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut out = std::collections::BTreeMap::new();
    let mut rest = source;
    while let Some(pos) = rest.find("invoke<") {
        rest = &rest[pos..];
        let name_start = rest.find("(\"").expect("invoke sans nom de commande") + 2;
        let name_end = name_start + rest[name_start..].find('"').expect("nom non fermé");
        let name = rest[name_start..name_end].to_owned();
        let tail = rest[name_end + 1..].trim_start();
        let args = match tail.strip_prefix(',').map(str::trim_start) {
            Some(obj) if obj.starts_with('{') => obj[1..obj.find('}').expect("objet non fermé")]
                .split(',')
                .map(|k| k.split(':').next().unwrap_or("").trim().to_owned())
                .filter(|k| !k.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        out.insert(name, args);
        rest = &rest[name_end..];
    }
    out
}

/// Chaque `invoke` du front cible une commande existante avec exactement les
/// noms d'arguments déclarés côté Rust (le contrat est en snake_case, voir le
/// test ci-dessus) — sinon l'appel échoue dans l'app réelle alors que les
/// tests front, qui simulent l'IPC, restent verts.
#[test]
fn les_arguments_envoyes_par_le_front_correspondent_aux_signatures_rust() {
    let root = env!("CARGO_MANIFEST_DIR");
    let rust =
        rust_command_args(&std::fs::read_to_string(format!("{root}/src/ipc/mod.rs")).unwrap());
    let front =
        front_invoke_args(&std::fs::read_to_string(format!("{root}/../src/ipc.ts")).unwrap());
    assert!(front.len() >= 10, "parse de src/ipc.ts suspect : {front:?}");
    for (command, mut sent) in front {
        let mut expected = rust
            .get(&command)
            .unwrap_or_else(|| panic!("le front invoque `{command}`, absente de src/ipc/mod.rs"))
            .clone();
        sent.sort();
        expected.sort();
        assert_eq!(sent, expected, "arguments de `{command}` : front ≠ Rust");
    }
}
