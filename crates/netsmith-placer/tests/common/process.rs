//! The process of a board of the new language, as the reset road builds it (switch plan,
//! H-proc): std-next's process, checked, resolved and read at the process seam. The tests of the
//! placer, the router, netsmith-3d and netsmith-fabricate have it through `common`, and the unit
//! tests of the placer, the router and netsmith-pcb as a `#[path]` module of their own.
#![allow(dead_code)] // each crate uses some of these

/// The source of a board `T` made by `process`, imported by `import`, narrowed by `narrowings`.
pub fn board_of<'a>(
    import: &str,
    process: &str,
    narrowings: impl IntoIterator<Item = &'a str>,
) -> String {
    let body: String = narrowings
        .into_iter()
        .map(|n| format!("        {n}\n"))
        .collect();
    format!("{import}\n\nboard T {{\n    .process: {process} {{\n{body}    }}\n}}\n")
}

/// The process of the board `T` of `source`, a file of the new language beside std-next, as the
/// reset road builds it: checked, resolved, and read at the process seam
/// (`netsmith_pipeline::reset::process::process_of`, switch plan H-proc). Each inner layer is a
/// signal layer there: a plane is an area of the board (P9 4.8 rule 2), which [`with_planes`]
/// stands for.
///
/// It is built on a thread of its own, outside the caller's job (`netsmith_core::job`): the
/// resolve counts its work, and a test that limits or listens to the work of the stage it tests
/// would count the process's too.
pub fn process_of(source: &str) -> netsmith_core::Process {
    std::thread::scope(|s| {
        s.spawn(|| resolved_process(source))
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn resolved_process(source: &str) -> netsmith_core::Process {
    use netsmith_pipeline::reset;
    let mut sources = reset::embedded_std().clone();
    let module = netsmith_semantics::ModulePath(vec!["t".into(), "t".into()]);
    sources.modules.insert(
        module.clone(),
        netsmith_semantics::SourceFile {
            name: "t/t.nsm".into(),
            text: source.into(),
        },
    );
    let checked = netsmith_semantics::check(&sources, &reset::options());
    assert!(checked.is_ok(), "{}", checked.render());
    let unit = checked
        .program
        .def_named(&module, "T")
        .expect("the source has a board T");
    let project = netsmith_resolve::Project {
        checked: &checked,
        prefs: netsmith_resolve::Preferences::default(),
        lock: None,
        locked: false,
    };
    let done = netsmith_resolve::resolve(&project, unit);
    let errors: Vec<&str> = done
        .diagnostics
        .iter()
        .filter(|d| d.severity == netsmith_semantics::Severity::Error)
        .map(|d| d.message.as_str())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    reset::process::process_of(&checked, &done, netsmith_elaborate::model::InstId::BOARD)
        .unwrap_or_else(|e| panic!("{e:#?}"))
        .expect("the board has a process")
}

/// `process` with each inner layer of `planes` (1 is `In1.Cu`) a plane on its net, as the
/// design stage makes an inner layer that an area of the net is on (P9 4.8 rule 2).
pub fn with_planes(
    mut process: netsmith_core::Process,
    planes: &[(usize, &str)],
) -> netsmith_core::Process {
    let inner = process
        .stackup
        .inner
        .as_mut()
        .expect("a process of more than two layers");
    for (layer, net) in planes {
        inner.layers[layer - 1] = netsmith_core::InnerUse::Plane(net.to_string());
    }
    process
}
