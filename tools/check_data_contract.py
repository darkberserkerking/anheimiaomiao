"""校验离线数据契约：来源、版本、可信度与数值区间。

用法：python tools/check_data_contract.py
退出码：0 全部通过；1 存在违规。

只读取本地 data/offline/*.json，不联网。
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data" / "offline"
SCHEMA = DATA / "offline-pack.schema.json"

errors: list[str] = []
warnings: list[str] = []


def load(path: Path) -> dict | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return None
    except json.JSONDecodeError as exc:
        errors.append(f"{path.name}: JSON 解析失败：{exc}")
        return None


def check_provenance(name: str, doc: dict, policy: dict) -> None:
    for key in policy["requiredTopLevel"]:
        if key not in doc:
            errors.append(f"{name}: 缺少顶层字段 {key}")
    source = doc.get("source")
    if not isinstance(source, dict):
        errors.append(f"{name}: source 必须是对象")
        return
    for key in policy["requiredSourceFields"]:
        if not source.get(key):
            errors.append(f"{name}: source.{key} 为空")
    if doc.get("game") != "diablo4":
        errors.append(f"{name}: game 应为 diablo4，实际 {doc.get('game')!r}")
    if not str(doc.get("gameVersion", "")).strip():
        errors.append(f"{name}: gameVersion 为空")
    if not str(doc.get("season", "")).strip():
        errors.append(f"{name}: season 为空")


def check_entries(name: str, doc: dict, policy: dict, key: str) -> int:
    entries = doc.get(key)
    if not isinstance(entries, list) or not entries:
        errors.append(f"{name}: {key} 必须是非空数组")
        return 0

    allowed = set(policy["confidenceValues"])
    for index, entry in enumerate(entries):
        label = f"{name}[{index}]"
        for field in policy["requiredEntryFields"]:
            if not entry.get(field):
                errors.append(f"{label}: 缺少 {field}")
        confidence = entry.get("confidence")
        if confidence not in allowed:
            errors.append(f"{label}: confidence 非法 {confidence!r}")
        low, high = entry.get("minValue"), entry.get("maxValue")
        if low is not None and high is not None:
            try:
                if float(low) > float(high):
                    errors.append(f"{label}: minValue > maxValue")
            except (TypeError, ValueError):
                errors.append(f"{label}: minValue/maxValue 不是数字")
        if confidence == "unverified":
            warnings.append(f"{label}: unverified（禁止参与自动判定）")
    return len(entries)


def main() -> int:
    if not SCHEMA.exists():
        print("缺少 data/offline/offline-pack.schema.json")
        return 1
    schema = load(SCHEMA) or {}
    policy = schema.get("provenancePolicy", {})
    if not policy:
        print("schema 缺少 provenancePolicy")
        return 1

    files = schema.get("files", {})
    rows: list[tuple[str, str, int]] = []

    for name, spec in files.items():
        doc = load(DATA / name)
        if doc is None:
            if (DATA / name).exists():
                continue
            errors.append(f"{name}: 文件缺失")
            continue

        required = spec.get("required", [])
        for key in required:
            if key not in doc:
                errors.append(f"{name}: 缺少必需字段 {key}")

        provenance = spec.get("provenance")
        if provenance in {"required", "partial"}:
            check_provenance(name, doc, policy)

        count = 0
        for container in ("affixes", "candidates", "uniqueItems", "tools", "events", "announcements"):
            if container in doc and provenance == "required":
                count = check_entries(name, doc, policy, container)

        rows.append((name, provenance or "legacy", count or 1))

    print(f"{'文件':42} {'来源级别':10} 条目")
    print("-" * 66)
    for name, level, count in rows:
        print(f"{name:42} {level:10} {count}")

    if warnings:
        print("\n提示：")
        for item in warnings:
            print(f"  - {item}")

    if errors:
        print("\n错误：")
        for item in errors:
            print(f"  - {item}")
        print(f"\n共 {len(errors)} 个错误")
        return 1

    print("\n数据契约校验通过")
    return 0


if __name__ == "__main__":
    sys.exit(main())
