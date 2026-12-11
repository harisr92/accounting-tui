use bigdecimal::BigDecimal;
use redb::{ReadableDatabase, ReadableTable};

use crate::demo;
use crate::domain::{Billing, Client, ClientDetails, Project, ProjectId, ProjectStatus};
use crate::storage::tables::{PROJECT_SUMMARIES, PROJECTS};
use crate::storage::{ClientRecord, ClientRepository, ProjectRepository, StorageError, Store};

fn store_with_samples() -> (Store, Vec<Project>) {
    let store = Store::in_memory().unwrap();
    let projects = demo::projects().unwrap();
    let mut repo = store.repository();
    for project in &projects {
        repo.save(project).unwrap();
    }
    (store, projects)
}

/// Overwrite a stored project with hand-edited JSON
fn write_raw(store: &Store, id: ProjectId, json: &serde_json::Value) {
    let bytes = serde_json::to_vec(json).unwrap();
    let txn = store.database().begin_write().unwrap();
    txn.open_table(PROJECTS)
        .unwrap()
        .insert(id.as_uuid(), bytes.as_slice())
        .unwrap();
    txn.commit().unwrap();
}

#[test]
fn saves_and_loads_projects() {
    let (store, projects) = store_with_samples();
    let repo = store.repository();
    for project in &projects {
        assert_eq!(&repo.load(project.id()).unwrap(), project);
    }
}

#[test]
fn lists_summaries_sorted_by_name() {
    let (store, _) = store_with_samples();
    let names: Vec<String> = store
        .repository()
        .list()
        .unwrap()
        .iter()
        .map(|s| s.name().to_owned())
        .collect();
    assert_eq!(
        names,
        ["API Audit", "Data Pipeline", "Mobile App", "Website Revamp"]
    );
}

#[test]
fn save_replaces_project_and_summary_together() {
    let (store, mut projects) = store_with_samples();
    let mut repo = store.repository();
    let website = &mut projects[0];
    website.invoice_milestone(2, "T-1").unwrap();
    repo.save(website).unwrap();

    let summary = repo
        .list()
        .unwrap()
        .into_iter()
        .find(|s| s.id() == website.id())
        .unwrap();
    assert_eq!(summary.status(), ProjectStatus::Completed);
    assert_eq!(
        repo.load(website.id()).unwrap().status(),
        ProjectStatus::Completed
    );
    assert_eq!(repo.list().unwrap().len(), 4);
}

#[test]
fn delete_removes_project_and_summary() {
    let (store, projects) = store_with_samples();
    let mut repo = store.repository();
    let id = projects[1].id();
    repo.delete(id).unwrap();

    assert!(matches!(
        repo.load(id),
        Err(StorageError::ProjectNotFound(_))
    ));
    assert!(repo.list().unwrap().iter().all(|s| s.id() != id));
    let txn = store.database().begin_read().unwrap();
    let summaries = txn.open_table(PROJECT_SUMMARIES).unwrap();
    assert!(summaries.get(id.as_uuid()).unwrap().is_none());
}

#[test]
fn missing_project_is_not_found() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let id = ProjectId::generate();
    assert!(matches!(
        repo.load(id),
        Err(StorageError::ProjectNotFound(_))
    ));
    assert!(matches!(
        repo.delete(id),
        Err(StorageError::ProjectNotFound(_))
    ));
}

#[test]
fn stored_derived_fields_are_recomputed_on_load() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let mut project = Project::new("Site", "Acme", None, Billing::Fixed).unwrap();
    let due = chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    project
        .add_milestone("A", due, Some(BigDecimal::from(100)))
        .unwrap();
    repo.save(&project).unwrap();

    let mut json = serde_json::to_value(&project).unwrap();
    json["total_amount"] = "999".into();
    json["status"] = "PAID".into();
    write_raw(&store, project.id(), &json);

    let loaded = repo.load(project.id()).unwrap();
    assert_eq!(loaded.total_amount(), &BigDecimal::from(100));
    assert_eq!(loaded.status(), ProjectStatus::Active);
}

#[test]
fn invalid_stored_project_is_rejected_with_its_key() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let project = Project::new("Site", "Acme", None, Billing::Fixed).unwrap();
    repo.save(&project).unwrap();

    let mut json = serde_json::to_value(&project).unwrap();
    json["client_gstin"] = "29ABCDE1234F1Z5".into();
    write_raw(&store, project.id(), &json);

    match repo.load(project.id()) {
        Err(StorageError::Codec { table, key, .. }) => {
            assert_eq!(table, "projects");
            assert_eq!(key, project.id().to_string());
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn a_project_saved_with_its_client_writes_both_and_clients_list_by_name() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    for name in ["globex", "Acme", "Beta"] {
        let project = Project::new("Site", name, None, Billing::Fixed).unwrap();
        let client = Client::new(project.client_details()).unwrap();
        repo.save_with_client(&project, &client).unwrap();
        assert_eq!(repo.load(project.id()).unwrap(), project);
    }

    let names: Vec<String> = repo
        .clients()
        .unwrap()
        .iter()
        .map(|c| c.name().to_owned())
        .collect();
    assert_eq!(names, ["Acme", "Beta", "globex"]);
}

#[test]
fn saving_a_client_again_replaces_its_record() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let project = Project::new("Site", "Acme", None, Billing::Fixed).unwrap();
    let mut client = Client::new(project.client_details()).unwrap();
    repo.save_with_client(&project, &client).unwrap();

    client
        .update(ClientDetails {
            address: vec!["Pune".to_owned()],
            ..ClientDetails::named("Acme", None)
        })
        .unwrap();
    repo.save_with_client(&project, &client).unwrap();

    assert_eq!(repo.clients().unwrap(), [client]);
}

#[test]
fn a_client_is_saved_with_the_projects_taking_their_details() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let mut project = Project::new("Site", "Acme", None, Billing::Fixed).unwrap();
    let mut client = Client::new(project.client_details()).unwrap();
    repo.save_with_client(&project, &client).unwrap();

    let corrected = ClientDetails {
        address: vec!["Pune".to_owned()],
        ..ClientDetails::named("Acme", None)
    };
    client.update(corrected.clone()).unwrap();
    project.adopt_client(corrected).unwrap();
    repo.save_client(&ClientRecord {
        client: &client,
        projects: std::slice::from_ref(&project),
        removed: None,
    })
    .unwrap();

    assert_eq!(repo.clients().unwrap(), [client]);
    assert_eq!(repo.load(project.id()).unwrap(), project);
}

#[test]
fn a_merged_client_goes_in_the_same_write() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let mut acme = Client::new(ClientDetails::named("Acme", None)).unwrap();
    let typo = Client::new(ClientDetails::named("Acmee", None)).unwrap();
    let project = Project::new("Site", "Acmee", None, Billing::Fixed).unwrap();
    repo.save_with_client(&project, &typo).unwrap();
    repo.save_client(&ClientRecord {
        client: &acme,
        projects: &[],
        removed: None,
    })
    .unwrap();

    acme.absorb(&typo).unwrap();
    repo.save_client(&ClientRecord {
        client: &acme,
        projects: &[],
        removed: Some(typo.id()),
    })
    .unwrap();

    assert_eq!(repo.clients().unwrap(), [acme]);
}

#[test]
fn a_client_is_deleted_on_their_own() {
    let store = Store::in_memory().unwrap();
    let mut repo = store.repository();
    let acme = Client::new(ClientDetails::named("Acme", None)).unwrap();
    let globex = Client::new(ClientDetails::named("Globex", None)).unwrap();
    for client in [&acme, &globex] {
        repo.save_client(&ClientRecord {
            client,
            projects: &[],
            removed: None,
        })
        .unwrap();
    }

    repo.delete_client(globex.id()).unwrap();

    assert_eq!(repo.clients().unwrap(), [acme]);
    assert!(matches!(
        repo.delete_client(globex.id()),
        Err(StorageError::ClientNotFound(_))
    ));
}
