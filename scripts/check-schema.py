"""Check generated block fixtures against the same schema sent to agy."""
import json
import pathlib
import sys

from jsonschema import Draft7Validator

schema = json.load(sys.stdin)
Draft7Validator.check_schema(schema)
blocks = schema["properties"]["sections"]["items"]["properties"]["blocks"]["items"]
validator = Draft7Validator(blocks)
cases = json.loads(pathlib.Path("crates/core/tests/blocks.json").read_text())
for key in ["valid", "invalid"]:
    for block in cases[key]:
        if validator.is_valid(block) != (key == "valid"):
            raise ValueError(f"Expected {key} block: {block}")
    print(f"Checked {len(cases[key])} {key} blocks")
