//! Changes relations in the library, for a map that shows them.

use huangnotes_base::api::{Result, call, tell};
use huangnotes_base::types::GraphEdge;
use huangnotes_base::{Id, Window, attempt, with};
use serde_json::json;

use super::RelationMap;
use super::editing::{Editing, Ends, Step, Work};
use crate::board::known::refresh;

/// Does something with the map, if it is still there.
async fn on_map<R: 'static>(id: Id<RelationMap>, work: impl FnOnce(&mut Editing) -> R + 'static) -> Option<R> {
    with(move |w: &mut Window, _| w.get_mut(id).map(|part| work(&mut part.map))).await
}

/// The id a relation has now.
async fn current(id: Id<RelationMap>, relation: String) -> String {
    let known = relation.clone();
    on_map(id, move |map| map.current(&relation)).await.unwrap_or(known)
}

/// Returns the new id.
async fn bring(id: Id<RelationMap>, ends: Ends, before: Option<String>) -> Result<String> {
    on_map(id, Editing::rest).await;
    let new: String = call("relation.add", json!({ "from": ends.from, "to": ends.to, "label": ends.label })).await?;
    if let Some(before) = before {
        let new = new.clone();
        on_map(id, move |map| map.renew(&before, &new)).await;
    }
    refresh(id).await;
    Ok(new)
}

async fn take(id: Id<RelationMap>, relation: String) -> Result<()> {
    let now = current(id, relation).await;
    tell("relation.remove", json!({ "id": now })).await?;
    on_map(id, move |map| {
        if map.relation.as_ref() == Some(&now) {
            map.relation = None;
        }
    })
    .await;
    refresh(id).await;
    Ok(())
}

async fn rename_to(id: Id<RelationMap>, relation: String, label: String) -> Result<()> {
    tell("relation.rename", json!({ "id": current(id, relation).await, "label": label })).await?;
    refresh(id).await;
    Ok(())
}

async fn swap(id: Id<RelationMap>, relation: String, ends: Ends) -> Result<()> {
    let old = current(id, relation.clone()).await;
    let new = bring(id, ends, Some(relation)).await?;
    on_map(id, |map| map.relation = Some(new)).await;
    tell("relation.remove", json!({ "id": old })).await?;
    refresh(id).await;
    Ok(())
}

/// A step back or forth that needs the library. Its button waits until that is done.
pub fn carry_out(id: Id<RelationMap>, work: Work) {
    attempt(async move {
        let done = match work {
            Work::Bring { ends, before } => bring(id, ends, before).await.map(drop),
            Work::Take { id: relation } => take(id, relation).await,
            Work::Rename { id: relation, label } => rename_to(id, relation, label).await,
            Work::Turn { id: relation, ends } => swap(id, relation, ends).await,
        };
        let worked = done.is_ok();
        on_map(id, move |map| map.undo.finish(worked)).await;
        done
    });
}

pub async fn relate(id: Id<RelationMap>, ends: Ends) -> Result<()> {
    let new = bring(id, ends.clone(), None).await?;
    on_map(id, |map| {
        map.pick_relation(Some(new.clone()));
        map.undo.push(Step::Added { id: new, ends });
    })
    .await;
    Ok(())
}

pub async fn rename(id: Id<RelationMap>, edge: GraphEdge, label: String) -> Result<()> {
    let Some(relation) = edge.id.filter(|_| label != edge.label) else { return Ok(()) };
    rename_to(id, relation.clone(), label.clone()).await?;
    on_map(id, |map| map.undo.push(Step::Renamed { id: relation, before: edge.label, after: label })).await;
    Ok(())
}

pub async fn unrelate(id: Id<RelationMap>, edge: GraphEdge) -> Result<()> {
    let Some(relation) = edge.id.clone() else { return Ok(()) };
    take(id, relation.clone()).await?;
    on_map(id, move |map| map.undo.push(Step::Removed { id: relation, ends: Ends::of(&edge) })).await;
    Ok(())
}

/// Lets a relation start at its other end.
pub async fn turn(id: Id<RelationMap>, edge: GraphEdge) -> Result<()> {
    let Some(relation) = edge.id.clone() else { return Ok(()) };
    let before = Ends::of(&edge);
    swap(id, relation.clone(), before.turned()).await?;
    on_map(id, move |map| map.undo.push(Step::Turned { id: relation, before })).await;
    Ok(())
}
