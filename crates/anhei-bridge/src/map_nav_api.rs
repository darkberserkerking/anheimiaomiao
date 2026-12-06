//! 地图导航（P3）：离线地图数据、搜索、巡游路线与本地 A* 寻路。
//!
//! 数据只读 `data/offline/`；不联网、无会员限制。人物实时定位与点击行走执行待后续接入。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// 区域。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub level_min: u32,
    #[serde(default)]
    pub level_max: u32,
}

/// 兴趣点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poi {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

/// 地名条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapName {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub name: String,
}

/// 巡游路线。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

/// 离线地图数据。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapData {
    pub regions: Vec<Region>,
    pub pois: Vec<Poi>,
    pub names: Vec<MapName>,
    pub routes: Vec<Route>,
}

fn load_value(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("读取失败：{error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("JSON 解析失败：{error}"))
}

fn load_array<T: for<'de> Deserialize<'de>>(
    path: &Path,
    key: &str,
) -> Result<Vec<T>, String> {
    let value = load_value(path)?;
    let items = value
        .get(key)
        .and_then(|items| items.as_array())
        .cloned()
        .unwrap_or_default();
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        if let Ok(entry) = serde_json::from_value::<T>(item) {
            result.push(entry);
        }
    }
    Ok(result)
}

/// 读取离线地图数据。
pub fn load_map(root: &Path) -> Result<MapData, String> {
    let dir = root.join("data").join("offline");
    Ok(MapData {
        regions: load_array(&dir.join("regions.json"), "regions")?,
        pois: load_array(&dir.join("poi-locations.json"), "pois")?,
        names: load_array(&dir.join("world-map-names.json"), "names")?,
        routes: load_array(&dir.join("worm-routes.json"), "routes")?,
    })
}

/// 地图边界：POI/路线坐标最大值 + 外边距，最小 800×600。
pub fn map_bounds(map: &MapData) -> (f32, f32) {
    let mut width = 800.0f32;
    let mut height = 600.0f32;
    for poi in &map.pois {
        width = width.max(poi.x + 120.0);
        height = height.max(poi.y + 120.0);
    }
    for route in &map.routes {
        for point in &route.points {
            width = width.max(point.x + 120.0);
            height = height.max(point.y + 120.0);
        }
    }
    (width, height)
}

/// 搜索地名与 POI（名称/区域/类型）。
pub fn search(map: &MapData, query: &str, limit: usize) -> Vec<Value> {
    let query = query.trim().to_lowercase();
    let mut results = Vec::new();
    if !query.is_empty() {
        for poi in &map.pois {
            if poi.name.to_lowercase().contains(&query) || poi.kind.to_lowercase().contains(&query) {
                results.push(json!({
                    "type": "poi", "id": poi.id, "name": poi.name, "kind": poi.kind,
                    "x": poi.x, "y": poi.y,
                }));
            }
        }
        for name in &map.names {
            if name.name.to_lowercase().contains(&query)
                || name.region.to_lowercase().contains(&query)
            {
                results.push(json!({
                    "type": "name", "id": name.id, "name": name.name, "region": name.region,
                }));
            }
        }
        for region in &map.regions {
            if region.name.to_lowercase().contains(&query) {
                results.push(json!({
                    "type": "region", "id": region.id, "name": region.name,
                    "levelMin": region.level_min, "levelMax": region.level_max,
                }));
            }
        }
    }
    results.truncate(limit);
    results
}

/// 路线查找。
pub fn route_by_id<'a>(map: &'a MapData, id: &str) -> Option<&'a Route> {
    map.routes.iter().find(|route| route.id == id)
}

/// A* 网格寻路：四方向，格大小 `cell` 像素，障碍为矩形并外扩 `clearance`。
///
/// 返回从 `from` 到 `to` 的折线（含起点与终点）；无路可走返回 None。
pub fn find_path(
    from: (f32, f32),
    to: (f32, f32),
    bounds: (f32, f32),
    cell: f32,
    obstacles: &[(f32, f32, f32, f32)],
    clearance: f32,
) -> Option<Vec<(f32, f32)>> {
    let cell = cell.max(8.0);
    let columns = ((bounds.0 / cell).ceil() as usize).max(1);
    let rows = ((bounds.1 / cell).ceil() as usize).max(1);
    let to_cell = |x: f32, y: f32| -> (i32, i32) {
        (
            (x / cell).floor() as i32,
            (y / cell).floor() as i32,
        )
    };
    let blocked = |cx: i32, cy: i32| -> bool {
        if cx < 0 || cy < 0 || cx as usize >= columns || cy as usize >= rows {
            return true;
        }
        let x = cx as f32 * cell + cell / 2.0;
        let y = cy as f32 * cell + cell / 2.0;
        obstacles.iter().any(|(ox, oy, ow, oh)| {
            x >= ox - clearance
                && x <= ox + ow + clearance
                && y >= oy - clearance
                && y <= oy + oh + clearance
        })
    };
    let (sx, sy) = to_cell(from.0, from.1);
    let (tx, ty) = to_cell(to.0, to.1);
    if blocked(sx, sy) || blocked(tx, ty) {
        return None;
    }
    if (sx, sy) == (tx, ty) {
        return Some(vec![from, to]);
    }
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashMap};
    let key = |x: i32, y: i32| (x, y);
    let heuristic = |x: i32, y: i32| -> i32 { (x - tx).abs() + (y - ty).abs() };
    let mut open: BinaryHeap<Reverse<(i32, i32, i32)>> = BinaryHeap::new();
    let mut cost: HashMap<(i32, i32), i32> = HashMap::new();
    let mut parent: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    cost.insert(key(sx, sy), 0);
    open.push(Reverse((heuristic(sx, sy), sx, sy)));
    let mut found = false;
    while let Some(Reverse((_score, cx, cy))) = open.pop() {
        if (cx, cy) == (tx, ty) {
            found = true;
            break;
        }
        let base = *cost.get(&key(cx, cy)).unwrap_or(&i32::MAX);
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = cx + dx;
            let ny = cy + dy;
            if blocked(nx, ny) {
                continue;
            }
            let next_cost = base + 1;
            let entry = cost.entry(key(nx, ny)).or_insert(i32::MAX);
            if next_cost < *entry {
                *entry = next_cost;
                parent.insert(key(nx, ny), (cx, cy));
                open.push(Reverse((next_cost + heuristic(nx, ny), nx, ny)));
            }
        }
    }
    if !found {
        return None;
    }
    let mut cells = Vec::new();
    let mut current = (tx, ty);
    while current != (sx, sy) {
        cells.push(current);
        current = *parent.get(&current)?;
    }
    cells.push((sx, sy));
    cells.reverse();
    let mut path: Vec<(f32, f32)> = Vec::with_capacity(cells.len() + 2);
    path.push(from);
    for (cx, cy) in cells.into_iter().skip(1) {
        path.push((cx as f32 * cell + cell / 2.0, cy as f32 * cell + cell / 2.0));
    }
    path.push(to);
    Some(path)
}

fn map_root() -> std::path::PathBuf {
    crate::state::root_dir()
}

/// `GET /api/map/data`
pub fn data_handler(_request: &crate::Request) -> Value {
    match load_map(&map_root()) {
        Ok(map) => {
            let (width, height) = map_bounds(&map);
            let kinds: Vec<String> = {
                let mut kinds: Vec<String> =
                    map.pois.iter().map(|poi| poi.kind.clone()).collect();
                kinds.sort();
                kinds.dedup();
                kinds
            };
            json!({
                "ok": true,
                "regions": map.regions,
                "pois": map.pois,
                "routes": map.routes,
                "namesCount": map.names.len(),
                "kinds": kinds,
                "bounds": { "width": width, "height": height },
            })
        }
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `GET /api/map/search?q=`
pub fn search_handler(request: &crate::Request) -> Value {
    let query = request.param("q").unwrap_or("");
    match load_map(&map_root()) {
        Ok(map) => json!({ "ok": true, "results": search(&map, query, 50) }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `GET /api/map/route?id=`
pub fn route_handler(request: &crate::Request) -> Value {
    let id = request.param("id").unwrap_or("");
    match load_map(&map_root()) {
        Ok(map) => match route_by_id(&map, id) {
            Some(route) => json!({ "ok": true, "route": route }),
            None => json!({ "ok": false, "error": format!("未找到路线：{id}") }),
        },
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

/// `POST /api/map/path` `{from:{x,y}, to:{x,y}, obstacles?:[{x,y,width,height}], cell?, clearance?}`
pub fn path_handler(request: &crate::Request) -> Value {
    let value = match crate::payload(request) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let point = |key: &str| -> Result<(f32, f32), String> {
        let item = value
            .get(key)
            .ok_or_else(|| format!("缺少 {key}"))?;
        let x = item
            .get("x")
            .and_then(|item| item.as_f64())
            .ok_or_else(|| format!("{key}.x 必须是数字"))? as f32;
        let y = item
            .get("y")
            .and_then(|item| item.as_f64())
            .ok_or_else(|| format!("{key}.y 必须是数字"))? as f32;
        Ok((x, y))
    };
    let from = match point("from") {
        Ok(point) => point,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let to = match point("to") {
        Ok(point) => point,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let map = load_map(&map_root()).unwrap_or_default();
    let (bounds_w, bounds_h) = map_bounds(&map);
    let obstacles: Vec<(f32, f32, f32, f32)> = value
        .get("obstacles")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some((
                        item.get("x")?.as_f64()? as f32,
                        item.get("y")?.as_f64()? as f32,
                        item.get("width")?.as_f64()? as f32,
                        item.get("height")?.as_f64()? as f32,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let cell = value
        .get("cell")
        .and_then(|item| item.as_f64())
        .unwrap_or(40.0) as f32;
    let clearance = value
        .get("clearance")
        .and_then(|item| item.as_f64())
        .unwrap_or(12.0) as f32;
    match find_path(from, to, (bounds_w, bounds_h), cell, &obstacles, clearance) {
        Some(path) => {
            let length: f32 = path
                .windows(2)
                .map(|pair| {
                    let dx = pair[1].0 - pair[0].0;
                    let dy = pair[1].1 - pair[0].1;
                    (dx * dx + dy * dy).sqrt()
                })
                .sum();
            json!({
                "ok": true,
                "path": path.iter().map(|(x, y)| json!({ "x": x, "y": y })).collect::<Vec<_>>(),
                "points": path.len(),
                "length": (length * 10.0).round() / 10.0,
            })
        }
        None => json!({ "ok": false, "error": "无可行路径（起点/终点被阻挡或不通）" }),
    }
}

#[cfg(test)]
mod tests {
    use super::{find_path, load_map, map_bounds, route_by_id, search};
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn loads_offline_map_data() {
        let map = load_map(&repo_root()).expect("load");
        assert!(!map.regions.is_empty());
        assert!(!map.pois.is_empty());
        assert!(!map.routes.is_empty());
        assert!(!map.names.is_empty());
        let (width, height) = map_bounds(&map);
        assert!(width >= 800.0 && height >= 600.0);
    }

    #[test]
    fn searches_pois_and_names() {
        let map = load_map(&repo_root()).expect("load");
        let hits = search(&map, "点位", 10);
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|item| item.get("type").is_some()));
        let region_hits = search(&map, "霜谷", 5);
        assert!(!region_hits.is_empty());
        assert!(search(&map, "", 5).is_empty());
    }

    #[test]
    fn finds_route_by_id() {
        let map = load_map(&repo_root()).expect("load");
        let route = route_by_id(&map, "route.ash_wastes").expect("route");
        assert!(route.points.len() >= 2);
        assert!(route_by_id(&map, "missing").is_none());
    }

    #[test]
    fn astar_goes_straight_on_empty_map() {
        let path = find_path((40.0, 40.0), (200.0, 40.0), (400.0, 200.0), 40.0, &[], 10.0)
            .expect("path");
        assert!(path.len() >= 3);
        assert_eq!(path.first().copied(), Some((40.0, 40.0)));
        assert_eq!(path.last().copied(), Some((200.0, 40.0)));
    }

    #[test]
    fn astar_routes_around_obstacle() {
        let obstacle = (80.0, 0.0, 40.0, 160.0);
        let path = find_path(
            (40.0, 40.0),
            (200.0, 40.0),
            (400.0, 200.0),
            40.0,
            &[obstacle],
            5.0,
        )
        .expect("path");
        assert!(path
            .iter()
            .any(|(_, y)| *y > 160.0), "应绕过障碍");
    }

    #[test]
    fn astar_returns_none_when_blocked() {
        let wall = (0.0, 0.0, 400.0, 400.0);
        assert!(find_path(
            (40.0, 40.0),
            (200.0, 200.0),
            (400.0, 400.0),
            40.0,
            &[wall],
            0.0
        )
        .is_none());
    }
}
