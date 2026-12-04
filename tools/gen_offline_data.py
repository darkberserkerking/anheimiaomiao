"""生成「暗黑喵喵」离线数据集（原创占位数据）。

仅使用标准库；产物写入 data/offline/。数据为可读的原创占位条目，
用户可手动替换为自行整理的数据，程序不联网。

运行：python tools/gen_offline_data.py
"""

from __future__ import annotations

import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "data" / "offline"

REGION_NAMES = ["灰烬荒原", "霜谷", "雷泽", "枯骨沙海", "幽影林", "熔岩裂谷"]
REGION_PREFIX = ["北境", "南岸", "东岭", "西陲", "中枢", "边垣"]
SUFFIX = ["营地", "废墟", "洞窟", "祭坛", "哨站", "古道", "渡口", "遗迹"]

POI_KINDS = [
    "altar", "chest", "event", "vendor", "boss", "waypoint",
    "shrine", "dungeon", "quest", "lore",
]


def gen_map_names(total: int = 1762) -> dict:
    items = []
    index = 0
    for region in REGION_NAMES:
        for prefix in REGION_PREFIX:
            for suffix in SUFFIX:
                index += 1
                if index > total:
                    break
                items.append(
                    {
                        "id": f"name.{index:04d}",
                        "region": region,
                        "name": f"{region}{prefix}{suffix}{index:04d}",
                    }
                )
            if index >= total:
                break
        if index >= total:
            break
    # 若模板不足则按序补齐，保证总量精确
    while len(items) < total:
        n = len(items) + 1
        items.append(
            {
                "id": f"name.{n:04d}",
                "region": REGION_NAMES[n % len(REGION_NAMES)],
                "name": f"无名之地{n:04d}",
            }
        )
    return {"schemaVersion": 1, "names": items}


def gen_regions() -> dict:
    return {
        "schemaVersion": 1,
        "regions": [
            {"id": f"region.{i:02d}", "name": name, "levelMin": 1 + i * 10, "levelMax": 10 + i * 10}
            for i, name in enumerate(REGION_NAMES, start=1)
        ],
    }


def gen_pois(total: int = 59) -> dict:
    pois = []
    for i in range(total):
        kind = POI_KINDS[i % len(POI_KINDS)]
        pois.append(
            {
                "id": f"poi.{i+1:03d}",
                "name": f"{POI_KINDS[i % len(POI_KINDS)]}点位{i+1:03d}",
                "kind": kind,
                "x": float(80 + (i % 20) * 60),
                "y": float(80 + (i // 20) * 60),
            }
        )
    return {"schemaVersion": 1, "pois": pois}


def gen_events() -> dict:
    return {
        "schemaVersion": 1,
        "anchorMs": 1700000000000,
        "events": [
            {"id": "event.world_boss", "name": "世界首领", "periodMs": 3600000, "offsetMs": 0, "durationMs": 900000},
            {"id": "event.legion", "name": "军团集结", "periodMs": 1800000, "offsetMs": 600000, "durationMs": 600000},
            {"id": "event.helltide", "name": "地狱狂潮", "periodMs": 4500000, "offsetMs": 1200000, "durationMs": 3600000},
        ],
        "disclaimer": "原创示例时间表；锚点与周期为占位值，实际时间请自行替换。",
    }


def gen_announcements() -> dict:
    return {
        "schemaVersion": 1,
        "announcements": [
            {"id": "notice.1", "title": "使用提示", "body": "本工具完全离线运行，不联网、不采集数据。"},
            {"id": "notice.2", "title": "快捷键", "body": "CTRL+F12 为全局急停，任何自动化运行中都可立即停止。"},
            {"id": "notice.3", "title": "风险自负", "body": "自动化可能违反游戏服务条款，使用前请自行评估风险。"},
        ],
    }


def gen_schema() -> dict:
    return {
        "schemaVersion": 1,
        "files": {
            "world-map-names.json": {"required": ["schemaVersion", "names"]},
            "regions.json": {"required": ["schemaVersion", "regions"]},
            "poi-locations.json": {"required": ["schemaVersion", "pois"]},
            "worm-routes.json": {"required": ["schemaVersion", "routes"]},
            "worm-tours.json": {"required": ["schemaVersion", "tours"]},
            "world-events-schedule.json": {"required": ["schemaVersion", "anchorMs", "events"]},
            "affixes.json": {"required": ["schemaVersion", "affixes"]},
            "enchant-candidates.json": {"required": ["schemaVersion", "candidates"]},
            "unique-items.json": {"required": ["schemaVersion", "uniqueItems"]},
            "mcp-tools.json": {"required": ["schemaVersion", "tools"]},
            "announcements.json": {"required": ["schemaVersion", "announcements"]},
        },
        "notes": "缺少任一必需字段时该文件按损坏处理，回退到内置默认副本并产生一条提示。",
    }


def load_json(path: Path) -> dict:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    files = {
        "offline-pack.schema.json": gen_schema(),
        "world-map-names.json": gen_map_names(),
        "regions.json": gen_regions(),
        "poi-locations.json": gen_pois(),
        "worm-routes.json": load_json(ROOT / "assets" / "world-atlas" / "worm-routes.json"),
        "worm-tours.json": load_json(ROOT / "assets" / "world-atlas" / "worm-tours.json"),
        "world-events-schedule.json": gen_events(),
        "affixes.json": load_json(ROOT / "assets" / "loot" / "affixes.json"),
        "enchant-candidates.json": load_json(ROOT / "assets" / "loot" / "enchant-candidates.json"),
        "unique-items.json": load_json(ROOT / "assets" / "loot" / "unique-items.json"),
        "mcp-tools.json": load_json(ROOT / "data" / "offline" / "mcp-tools.json")
        if (ROOT / "data" / "offline" / "mcp-tools.json").exists()
        else {"schemaVersion": 1, "tools": []},
        "announcements.json": gen_announcements(),
    }
    for name, payload in files.items():
        path = OUT / name
        path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"wrote {path.relative_to(ROOT)} ({os.path.getsize(path)} bytes)")


if __name__ == "__main__":
    main()
