use gateway_plugin_sdk::{
    Manifest,
    call::management::{
        ManagementPage, ManagementRegistration, ManagementResource, ManagementRoute,
    },
};

pub(crate) fn registration(manifest: &Manifest) -> ManagementRegistration {
    let routes = [
        super::GET_OVERVIEW,
        super::SAVE_SETTINGS,
        super::RESET_STATS,
        super::DRY_RUN_TEST,
    ]
    .into_iter()
    .map(|(method, path)| ManagementRoute {
        method: method.into(),
        path: path.into(),
        request_content_types: if method == "POST" {
            vec![super::JSON.into()]
        } else {
            vec![]
        },
        response_content_types: vec![super::JSON.into()],
    })
    .collect();

    ManagementRegistration {
        routes,
        resources: manifest
            .resources
            .keys()
            .map(|path| ManagementResource {
                path: path.clone(),
                public: false,
            })
            .collect(),
        pages: vec![ManagementPage {
            id: manifest.name.clone(),
            title: manifest.display_name.clone(),
            description: Some(manifest.description.clone()),
            entry: "web/index.html".into(),
            icon: None,
        }],
        callbacks: vec![],
    }
}
