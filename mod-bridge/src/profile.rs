//! Read-only preflight for a directory of unpacked Thunderstore packages.
//! No assembly inspection, execution, downloads or changes to the profile.
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::Read,
    path::Path,
};

type Version = [u32; 3];

fn version(text: &str) -> Result<Version, String> {
    let mut parts = text.split('.');
    let mut result = [0; 3];
    for field in &mut result {
        let part = parts.next().unwrap_or_default();
        if !part.bytes().all(|b| b.is_ascii_digit()) || part.len() > 1 && part.starts_with('0') {
            return Err(format!("invalid version {text:?}"));
        }
        *field = part
            .parse()
            .map_err(|_| format!("invalid version {text:?}"))?;
    }
    if parts.next().is_some() {
        return Err(format!("invalid version {text:?}"));
    }
    Ok(result)
}

fn display([a, b, c]: Version) -> String {
    format!("{a}.{b}.{c}")
}

fn package_id(text: &str) -> Result<String, String> {
    let valid =
        |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    match text.split_once('-') {
        Some((owner, name)) if valid(owner) && valid(name) => Ok(text.to_ascii_lowercase()),
        _ => Err(format!("invalid owner-name {text:?}")),
    }
}

#[derive(Debug)]
struct Package {
    id: String,
    version: Version,
    dependencies: BTreeSet<(String, Version)>,
}

fn parse(folder: &str, manifest: &Value) -> Result<Package, String> {
    let name = manifest["name"].as_str().ok_or("expected name")?;
    let number = manifest["version_number"]
        .as_str()
        .ok_or("expected version_number")?;
    let id = folder.strip_suffix(&format!("-{number}")).unwrap_or(folder);
    let (owner, folder_name) = id.split_once('-').ok_or("expected owner-name directory")?;
    if !folder_name.eq_ignore_ascii_case(name)
        || manifest
            .get("namespace")
            .is_some_and(|v| !v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(owner)))
    {
        return Err(format!(
            "directory does not match manifest for {name}-{number}"
        ));
    }
    let mut dependencies = BTreeSet::new();
    for dep in manifest["dependencies"]
        .as_array()
        .ok_or("expected dependencies array")?
    {
        let text = dep.as_str().ok_or("expected dependency string")?;
        let (dep_id, requested) = text
            .rsplit_once('-')
            .ok_or_else(|| format!("invalid dependency {text:?}"))?;
        dependencies.insert((package_id(dep_id)?, version(requested)?));
    }
    Ok(Package {
        id: package_id(id)?,
        version: version(number)?,
        dependencies,
    })
}

// One shortest manifest chain per (failure reason, provider identity, declared version).
// Traverse only an unambiguous provider meeting the requested minimum. A complete graph
// does not imply load order, API compatibility, or a successful runtime invocation.
fn manifest_closures(packages: &[Package]) -> Value {
    let mut providers: BTreeMap<&str, Vec<&Package>> = BTreeMap::new();
    for p in packages {
        providers.entry(&p.id).or_default().push(p);
    }
    let mut full = 0;
    let mut by_package = BTreeMap::new();
    for (&root, candidates) in &providers {
        let mut blockers = Vec::new();
        if let [start] = candidates.as_slice() {
            let mut parents: BTreeMap<&str, &str> = BTreeMap::from([(root, root)]);
            let mut queue = VecDeque::from([*start]);
            let mut reported = BTreeSet::new();
            while let Some(pkg) = queue.pop_front() {
                for (dep, declared) in &pkg.dependencies {
                    let candidates = providers
                        .get(dep.as_str())
                        .map(Vec::as_slice)
                        .unwrap_or(&[]);
                    let reason = match candidates {
                        [] => "missing",
                        [one] if one.version < *declared => "older",
                        [one] => {
                            // Only expansion is deduplicated: each incoming constraint was checked.
                            if let std::collections::btree_map::Entry::Vacant(slot) =
                                parents.entry(one.id.as_str())
                            {
                                slot.insert(pkg.id.as_str());
                                queue.push_back(*one);
                            }
                            continue;
                        }
                        _ => "ambiguous",
                    };
                    if reported.insert((reason, dep.as_str(), *declared)) {
                        let mut chain = vec![pkg.id.as_str()];
                        let mut id = pkg.id.as_str();
                        while id != root {
                            id = parents[id];
                            chain.push(id);
                        }
                        chain.reverse();
                        chain.push(dep.as_str());
                        blockers.push(json!({
                            "reason": reason, "dependency": dep, "declared": display(*declared),
                            "available": candidates.iter().map(|p| display(p.version)).collect::<Vec<_>>(),
                            "chain": chain
                        }));
                    }
                }
            }
        } else {
            blockers.push(json!({
                "reason":"ambiguous-root", "dependency":root, "declared":null,
                "available":candidates.iter().map(|p| display(p.version)).collect::<Vec<_>>(), "chain":[root]
            }));
        }
        let okay = blockers.is_empty();
        full += usize::from(okay);
        by_package.insert(
            root,
            json!({"declaredMinimumsMet":okay,"reachableBlockers":blockers}),
        );
    }
    json!({"scope":"declared manifest dependencies only; no runtime or load-order test",
           "providerIds":providers.len(), "declaredMinimumsMetCount":full, "byPackage":by_package})
}

fn report(mut packages: Vec<Package>) -> Result<Value, String> {
    if packages.is_empty() {
        return Err("empty package directory".into());
    }
    packages.sort_by(|a, b| (&a.id, a.version).cmp(&(&b.id, b.version)));
    let mut index: BTreeMap<&str, Vec<Version>> = BTreeMap::new();
    for pkg in &packages {
        index.entry(&pkg.id).or_default().push(pkg.version);
    }
    // Treat duplicate providers (even of the same version) as ambiguous.
    // Never pick a winner based on filesystem iteration order.
    let mut conflicts = Vec::new();
    let mut inventory = BTreeMap::new();
    for (&id, versions) in &index {
        inventory.insert(
            id,
            versions.iter().copied().map(display).collect::<Vec<_>>(),
        );
        if versions.len() > 1 {
            conflicts.push(id);
        }
    }
    let mut missing = vec![];
    let mut older = vec![];
    let mut newer = vec![];
    let mut ambiguous = vec![];
    let mut checked = 0;
    for pkg in &packages {
        for (id, declared) in &pkg.dependencies {
            checked += 1;
            let available = index
                .get(id.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let bucket = match available {
                [] => &mut missing,
                [v] if v < declared => &mut older,
                [v] if v > declared => &mut newer,
                [_] => continue,
                _ => &mut ambiguous,
            };
            bucket.push(json!({
                "requiredBy": format!("{}-{}", pkg.id, display(pkg.version)),
                "dependency": id, "declared": display(*declared),
                "available": inventory.get(id.as_str()).map(Vec::as_slice).unwrap_or_default()
            }));
        }
    }
    Ok(json!({
        "scope": "manifest-only", "runtimeTest": "not-run",
        "minimumsMet": conflicts.is_empty() && missing.is_empty() && older.is_empty(),
        "packageCount": packages.len(), "dependenciesChecked": checked,
        "packages": inventory, "conflicts": conflicts, "missing": missing,
        "older": older, "newer": newer, "ambiguous": ambiguous, "manifestClosure": manifest_closures(&packages),
    }))
}

fn read_package(path: &Path) -> Result<Package, String> {
    let folder = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("non-UTF-8 folder name")?;
    let manifest = path.join("manifest.json");
    if !manifest
        .symlink_metadata()
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err("expected a regular manifest.json file".into());
    }
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(&manifest)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("manifest.json exceeds 1 MiB".into());
    }
    let value = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
        .map_err(|e| e.to_string())?;
    parse(folder, &value)
}

/// Compare all direct declarations, including those of transitive providers.
/// A newer provider is reported separately and cannot establish runtime compatibility.
pub fn audit(root: &Path) -> Result<Value, String> {
    let mut directories = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        if ty.is_symlink() {
            return Err(format!("unexpected link: {}", entry.path().display()));
        }
        if ty.is_dir() {
            directories.push(entry.path());
        }
    }
    directories.sort();
    let mut packages = Vec::new();
    for path in directories {
        packages.push(
            read_package(&path)
                .map_err(|e| format!("{}: {e}", path.join("manifest.json").display()))?,
        );
    }
    report(packages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(folder: &str, number: &str, dependencies: &[&str]) -> Package {
        let name = folder.split('-').nth(1).unwrap();
        parse(
            folder,
            &json!({"name":name,"version_number":number,"dependencies":dependencies}),
        )
        .unwrap()
    }

    #[test]
    fn owners_and_numeric_versions_are_distinct() {
        let result = report(vec![
            package(
                "A-Suits-1.0.0",
                "1.0.0",
                &["B-Suits-0.7.9", "c-Suits-0.7.12"],
            ),
            package("B-Suits", "0.7.10", &[]),
            package("C-Suits", "0.7.3", &[]),
        ])
        .unwrap();
        assert_eq!(result["conflicts"], json!([]));
        assert_eq!(result["older"][0]["dependency"], "c-suits");
        assert_eq!(result["newer"][0]["dependency"], "b-suits");
        assert_eq!(result["minimumsMet"], false);
    }

    #[test]
    fn newer_is_reported_without_claiming_compatibility() {
        let result = report(vec![
            package("A-One", "1.0.0", &["B-Two-1.0.0"]),
            package("B-Two", "2.0.0", &[]),
        ])
        .unwrap();
        assert_eq!(result["minimumsMet"], true);
        assert_eq!(result["newer"][0]["available"], json!(["2.0.0"]));
        assert_eq!(result["runtimeTest"], "not-run");
    }

    #[test]
    fn transitive_gaps_and_cycles_do_not_depend_on_input_order() {
        let first = || package("A-One", "1.0.0", &["B-Two-1.0.0"]);
        let second = || package("B-Two", "1.0.0", &["A-One-1.0.0", "C-Three-1.0.0"]);
        let result = report(vec![first(), second()]).unwrap();
        assert_eq!(result, report(vec![second(), first()]).unwrap());
        assert_eq!(result["minimumsMet"], false);
        assert_eq!(result["dependenciesChecked"], 3);
        assert_eq!(result["missing"][0]["requiredBy"], "b-two-1.0.0");
        assert_eq!(result["missing"][0]["dependency"], "c-three");
    }

    #[test]
    fn conflicting_or_duplicate_providers_are_never_selected() {
        for other in ["1.0.0", "1.1.0"] {
            let result = report(vec![
                package("A-One", "1.0.0", &["B-Two-1.0.0"]),
                package("B-Two-1.0.0", "1.0.0", &[]),
                package("b-two", other, &[]),
            ])
            .unwrap();
            assert_eq!(result["minimumsMet"], false);
            assert_eq!(result["conflicts"], json!(["b-two"]));
            assert_eq!(result["ambiguous"][0]["available"], json!(["1.0.0", other]));
            assert_eq!(result["newer"], json!([]));
        }
    }

    #[test]
    fn closure_finds_shortest_missing_chain_despite_cycles_and_multiple_routes() {
        let p = |id: &str, deps: &[&str]| package(id, "1.0.0", deps);
        let r = report(vec![
            p("A-One", &["B-Two-1.0.0", "C-Three-1.0.0"]),
            p("B-Two", &["D-Four-1.0.0"]),
            p("D-Four", &["A-One-1.0.0", "X-Lost-1.0.0"]),
            p("C-Three", &["X-Lost-1.0.0"]),
            p("Z-Alone", &[]),
        ])
        .unwrap();
        let data = &r["manifestClosure"];
        assert_eq!(data["declaredMinimumsMetCount"], 1);
        let a = &data["byPackage"]["a-one"]["reachableBlockers"];
        assert_eq!(a.as_array().unwrap().len(), 1);
        assert_eq!(a[0]["chain"], json!(["a-one", "c-three", "x-lost"]));
        assert_eq!(a[0]["reason"], "missing");
        assert_eq!(data["byPackage"]["z-alone"]["declaredMinimumsMet"], true);
        assert_eq!(r["runtimeTest"], "not-run");
    }

    #[test]
    fn closure_rechecks_requirements_on_an_already_visited_provider() {
        let r = report(vec![
            package("A-One", "1.0.0", &["B-Two-1.0.0", "C-Three-1.0.0"]),
            package("B-Two", "1.2.0", &[]),
            package("C-Three", "1.0.0", &["B-Two-2.0.0"]),
        ])
        .unwrap();
        let a = &r["manifestClosure"]["byPackage"]["a-one"]["reachableBlockers"];
        assert_eq!(
            a,
            &json!([{"dependency":"b-two","declared":"2.0.0","reason":"older","available":["1.2.0"],"chain":["a-one","c-three","b-two"]}])
        );
        assert_eq!(r["manifestClosure"]["declaredMinimumsMetCount"], 1);
    }

    #[test]
    fn closure_does_not_choose_duplicate_providers_or_explore_a_chosen_variant() {
        let r = report(vec![
            package("A-One", "1.0.0", &["B-Two-1.0.0"]),
            package("B-Two", "1.0.0", &["X-Lost-1.0.0"]),
            package("B-Two", "1.1.0", &[]),
        ])
        .unwrap();
        let c = &r["manifestClosure"];
        assert_eq!(c["providerIds"], 2);
        assert_eq!(c["declaredMinimumsMetCount"], 0);
        let a = &c["byPackage"]["a-one"]["reachableBlockers"];
        assert_eq!(a.as_array().unwrap().len(), 1);
        assert_eq!(a[0]["reason"], "ambiguous");
        assert_eq!(a[0]["chain"], json!(["a-one", "b-two"]));
        let b = &c["byPackage"]["b-two"]["reachableBlockers"][0];
        assert_eq!(b["reason"], "ambiguous-root");
        assert_eq!(b["chain"], json!(["b-two"]));
    }

    #[test]
    fn malformed_or_mislabeled_inputs_fail_closed() {
        assert!(report(vec![]).is_err());
        let mut m =
            json!({"name":"One","namespace":"A","version_number":"1.2.3","dependencies":[]});
        assert!(parse("A-One-1.2.3", &m).is_ok());
        for wrong in ["A-One-1.2.4", "X-One", "A-Other"] {
            assert!(parse(wrong, &m).is_err());
        }
        for bad in [
            json!(null),
            json!([4]),
            json!(["B-Two-1.2"]),
            json!(["B-../Two-1.2.3"]),
            json!(["B-Two-1.+2.3"]),
            json!(["B-Two-1.2.3.4"]),
        ] {
            m["dependencies"] = bad;
            assert!(parse("A-One", &m).is_err());
        }
    }
}
