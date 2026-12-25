use super::*;
use iced::advanced::widget::Operation;
use openaec_ui::design::a11y::{menu, Found};
use serde_json::{json, Value};

struct Query<'a> {
    skip: usize,
    args: &'a Value,
    result: Option<Result<(Vec<String>, Option<usize>), String>>,
}

fn resolve(labels: &[String], args: &Value) -> Result<Option<usize>, String> {
    if let Some(value) = args.get("option_index") {
        if args.get("option").is_some() {
            return Err("give either option or option_index".into());
        }
        let index = value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("invalid option_index")?;
        if index >= labels.len() {
            return Err(format!(
                "option_index {index} is outside a list of {} options",
                labels.len()
            ));
        }
        return Ok(Some(index));
    }
    let Some(value) = args.get("option") else {
        return Ok(None);
    };
    let name = value
        .as_str()
        .ok_or("option must be a label")?
        .trim()
        .to_lowercase();
    let mut matched = labels
        .iter()
        .enumerate()
        .filter(|(_, s)| s.trim().to_lowercase() == name);
    let (index, _) = matched
        .next()
        .ok_or("unknown option; omit option to list the choices")?;
    if matched.next().is_some() {
        return Err("ambiguous option; use option_index".into());
    }
    Ok(Some(index))
}

impl Operation for Query<'_> {
    fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation)) {
        if self.result.is_none() {
            f(self);
        }
    }
    fn custom(
        &mut self,
        _: Option<&iced::widget::Id>,
        _: iced::Rectangle,
        value: &mut dyn std::any::Any,
    ) {
        if self.result.is_some() {
            return;
        }
        if let Some(info) = value.downcast_mut::<menu::Info>() {
            if self.skip == 0 {
                info.inspect = true;
            } else {
                self.skip -= 1;
            }
        }
        if let Some(options) = value.downcast_mut::<menu::Options>() {
            self.result = Some(resolve(&options.labels, self.args).map(|index| {
                options.choose = index;
                (std::mem::take(&mut options.labels), index)
            }));
        }
    }
}

impl Studio {
    pub(super) fn choose_menu(
        &self,
        found: &[Found],
        index: usize,
        args: &Value,
    ) -> Result<(Value, Vec<Msg>), String> {
        let control = &found[index];
        if control.menu.is_none() {
            return Err("select a ComboBox with option_count".into());
        }
        if args.get("file_path").is_some() {
            return Err("file_path requires a file button".into());
        }
        let mut renderer = crate::ui_control::kept_renderer();
        let mut window = iced_test::runtime::UserInterface::build(
            self.view(),
            self.layout_size(),
            Default::default(),
            &mut *renderer,
        );
        let mut query = Query {
            skip: found[..index].iter().filter(|f| f.menu.is_some()).count(),
            args,
            result: None,
        };
        window.operate(&*renderer, &mut query);
        let (options, choice) = query
            .result
            .ok_or("menu not available; refresh ui_controls")??;
        let mut messages = Vec::new();
        if choice.is_some() {
            // Focus on the temporary tree lets mapped widgets publish a selection.
            // A redraw would also publish the 3D viewport's initial size.
            let _ = window.update(
                &[iced::Event::Window(iced::window::Event::Focused)],
                iced::mouse::Cursor::Unavailable,
                &mut *renderer,
                &mut iced_test::core::clipboard::Null,
                &mut messages,
            );
            if messages.len() != 1 {
                return Err(format!("expected one menu action, got {}", messages.len()));
            }
        }
        let dry = args
            .get("dry_run")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let said: Vec<_> = messages
            .iter()
            .map(|m| format!("{m:?}").chars().take(240).collect::<String>())
            .collect();
        let result = json!({
            "control": crate::ui_control::describe(index, control),
            "options": options, "choice": choice, "messages": said, "answered": true,
            "dry_run": dry, "applied": choice.is_some() && !dry
        });
        if dry {
            messages.clear();
        }
        Ok((result, messages))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_labels_require_an_index() {
        let options = vec!["One".into(), "ONE".into(), "Two".into()];
        assert_eq!(
            resolve(&options, &json!({"option":" two "})).unwrap(),
            Some(2)
        );
        for args in [
            json!({"option":"one"}),
            json!({"option":"unknown"}),
            json!({"option_index":3}),
            json!({"option_index":-1}),
            json!({"option_index":0,"option":"One"}),
        ] {
            assert!(resolve(&options, &args).is_err());
        }
        assert_eq!(
            resolve(&options, &json!({"option_index":1})).unwrap(),
            Some(1)
        );
    }

    #[cfg(feature = "validator")]
    #[test]
    fn selecting_a_kind_of_clash_over_a_loaded_viewport_emits_one_action() {
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(crate::app::product_tests::validator::panel::two_blocks()));
        app.collab.refresh();
        let mut studio = Studio::new(app);
        studio.products = vec![Product::Viewer, Product::Validator];
        studio.set_product(Product::Validator);
        studio.app.collab.tab = crate::app::kinds::validator::state::Tab::Clashes;
        let _ = studio.app.collab_update(crate::app::collab::Event::EditClashSet(0));
        let _ = studio.app.collab_update(crate::app::collab::Event::ClashRuleOpen(Some(0)));
        let kind = |studio: &Studio| studio.app.collab.rule_sets[0].clashes[0].kind;
        let before = kind(&studio);
        let controls = studio.ui_controls();
        let index = controls
            .iter()
            .position(|f| f.node.name.ends_with("Soort regel") || f.node.name.ends_with("Rule kind"))
            .unwrap();
        assert!(
            crate::ui_control::find(&controls, &json!({"index":index, "role":"Button"})).is_err()
        );
        assert!(
            crate::ui_control::find(&controls, &json!({"index":index, "name":"gone"})).is_err()
        );
        let (listed, messages) = studio.choose_menu(&controls, index, &json!({})).unwrap();
        assert!(messages.is_empty());
        // the last kind of the list, which the first test is not
        let next = listed["options"].as_array().unwrap().len() - 1;
        let label = listed["options"][next].as_str().unwrap();
        let (preview, messages) = studio
            .choose_menu(
                &controls,
                index,
                &json!({"option_index":next,"dry_run":true}),
            )
            .unwrap();
        assert!(messages.is_empty());
        assert_eq!(preview["messages"].as_array().unwrap().len(), 1);
        assert_eq!(kind(&studio), before);
        let (_, messages) = studio
            .choose_menu(&controls, index, &json!({"option":label}))
            .unwrap();
        assert_eq!(messages.len(), 1);
        for action in messages {
            let _ = studio.update(action);
        }
        assert_ne!(kind(&studio), before);
    }
}
