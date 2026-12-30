#!/usr/bin/env python3
"""Verifies cross-language model/contract consistency and CPS module isolation."""
from pathlib import Path
import json
import re

ROOT = Path(__file__).resolve().parent.parent.parent

schema = json.loads((ROOT / "shared/models/schemas/jabaz-models.schema.json").read_text())
rust_models = (ROOT / "shared/models/rust/src/lib.rs").read_text()
ts_models = (ROOT / "shared/models/ts/index.ts").read_text()
kt_models = (ROOT / "shared/models/kotlin/JabazModels.kt").read_text()

# 1. Verify every $defs model name exists in Rust, TS, and Kotlin
for model_name in schema["$defs"].keys():
    assert model_name in rust_models, f"Missing {model_name} in Rust shared models"
    assert model_name in ts_models, f"Missing {model_name} in TS shared models"
    assert model_name in kt_models, f"Missing {model_name} in Kotlin shared models"

# 2. Verify CPS modules never import or call Discord or Auto-Join modules (strip comments)
rust_cps_code = "\n".join(
    line for line in (ROOT / "services/event-engine/src/cps_benchmark.rs").read_text().splitlines()
    if not line.lstrip().startswith("//")
)
assert "jabaz_discord" not in rust_cps_code, "Rust CPS module must not reference jabaz_discord!"
assert "join_coordinator" not in rust_cps_code, "Rust CPS module must not reference join_coordinator!"
assert "queue_monitor" not in rust_cps_code, "Rust CPS module must not reference queue_monitor!"

event_engine_cargo = (ROOT / "services/event-engine/Cargo.toml").read_text()
assert "jabaz-discord" not in event_engine_cargo, "event-engine must not depend on jabaz-discord!"

kt_cps_code = "\n".join(
    line for line in (ROOT / "apps/android/app/src/main/java/com/jabaz/queuejoiner/cps/CpsBenchmarkEngine.kt").read_text().splitlines()
    if not line.lstrip().startswith("//") and not line.lstrip().startswith("*")
)
assert "com.jabaz.queuejoiner.auth" not in kt_cps_code
assert "com.jabaz.queuejoiner.queue" not in kt_cps_code
assert "com.jabaz.queuejoiner.service" not in kt_cps_code

# 3. Verify no hardcoded secrets or forbidden password/user-token strings in code
secret_patterns = [
    re.compile(r"mfa\.[A-Za-z0-9_\-]{20,}"),
    re.compile(r"DISCORD_BOT_TOKEN\s*=\s*\"[A-Za-z0-9._\-]{20,}\""),
    re.compile(r"storePassword\s*=\s*\"[^\"]+\""),
    re.compile(r"keyPassword\s*=\s*\"[^\"]+\""),
]
for path in ROOT.rglob("*"):
    if any(part in {"target", "node_modules", ".git", "build", ".gradle", "dist"} for part in path.parts):
        continue
    if path.is_file() and path.suffix in {".rs", ".ts", ".tsx", ".kt", ".kts", ".json", ".yaml"}:
        if path.name == "verify_contracts.py" or "tests" in path.parts:
            continue
        content = path.read_text(errors="ignore")
        for pat in secret_patterns:
            assert not pat.search(content), f"Prohibited secret pattern in {path}"

print("Contract parity, CPS isolation, and static secret scan PASSED.")
