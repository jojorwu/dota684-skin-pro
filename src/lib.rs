//! Точка входа PyO3: экспорт функций ядра для Python.

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::PyModule;

mod api;
mod apply;
mod database;
mod mods;
mod patch;
mod registry;
mod vdf;
mod vpk;

fn err<E: std::fmt::Display>(e: E) -> PyErr {
    PyErr::new::<PyRuntimeError, _>(e.to_string())
}

#[pyfunction]
fn load_database(dota_dir: &str) -> PyResult<String> {
    serde_json::to_string(&api::load_database(dota_dir).map_err(err)?).map_err(err)
}

#[pyfunction]
fn get_heroes() -> PyResult<String> {
    serde_json::to_string(&api::get_heroes().map_err(err)?).map_err(err)
}

#[pyfunction]
fn get_hero_info(hero: &str) -> PyResult<String> {
    serde_json::to_string(&api::get_hero_info(hero).map_err(err)?).map_err(err)
}

#[pyfunction]
#[pyo3(signature = (hero, source_id, target_id = ""))]
fn get_preview(hero: &str, source_id: &str, target_id: &str) -> PyResult<String> {
    serde_json::to_string(&api::get_preview(hero, source_id, target_id).map_err(err)?).map_err(err)
}

#[pyfunction]
fn apply_skin(hero: &str, target_id: &str, source_id: &str) -> PyResult<String> {
    serde_json::to_string(&api::apply_skin(hero, target_id, source_id).map_err(err)?).map_err(err)
}

#[pyfunction]
fn list_mods() -> PyResult<String> {
    serde_json::to_string(&api::list_mods().map_err(err)?).map_err(err)
}

#[pyfunction]
fn remove_mod(index: usize) -> PyResult<String> {
    serde_json::to_string(&api::remove_mod(index).map_err(err)?).map_err(err)
}

#[pyfunction]
fn reset_all() -> PyResult<String> {
    serde_json::to_string(&api::reset_all().map_err(err)?).map_err(err)
}

#[pymodule]
fn dota_core(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(load_database, m)?)?;
    m.add_function(wrap_pyfunction!(get_heroes, m)?)?;
    m.add_function(wrap_pyfunction!(get_hero_info, m)?)?;
    m.add_function(wrap_pyfunction!(get_preview, m)?)?;
    m.add_function(wrap_pyfunction!(apply_skin, m)?)?;
    m.add_function(wrap_pyfunction!(list_mods, m)?)?;
    m.add_function(wrap_pyfunction!(remove_mod, m)?)?;
    m.add_function(wrap_pyfunction!(reset_all, m)?)?;
    Ok(())
}
