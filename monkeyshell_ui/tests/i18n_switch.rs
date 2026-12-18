use monkeyshell_ui::i18n::{Lang, language, set_language, tr, tr_args, tr_plural};

#[test]
fn the_language_can_be_switched_at_runtime_from_any_thread() {
    assert_eq!(language(), Lang::En);
    assert_eq!(tr("i18n.test.hello"), "Hello");
    set_language(Lang::Es);
    assert_eq!(tr("i18n.test.hello"), "Hola");
    assert_eq!(tr_args("i18n.test.greet", &[("name", "Ada")]), "Hola, Ada");
    assert_eq!(tr_plural("i18n.test.files", 2), "2 archivos");
    let from_thread = std::thread::spawn(|| tr("i18n.test.hello")).join().unwrap();
    assert_eq!(from_thread, "Hola");
    set_language(Lang::En);
    assert_eq!(tr("i18n.test.hello"), "Hello");
    assert_eq!(tr("missing.key.xyz"), "missing.key.xyz");
}
