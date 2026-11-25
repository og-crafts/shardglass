"""Seeds the `orders` index tests/e2e.cjs expects: python3 tests/seed.py http://127.0.0.1:9299 (deletes `orders` there first; throwaway clusters only)."""
import json, sys, urllib.error, urllib.request as u
U = sys.argv[1].rstrip("/")
if not U.startswith(("http://127.0.0.1:", "http://localhost:")): sys.exit("only a cluster on this computer")
try: u.urlopen(u.Request(U + "/orders", method="DELETE"))
except urllib.error.HTTPError as e:
    if e.code != 404: raise
b = "".join(json.dumps({"index": {"_id": str(i)}}) + "\n" + json.dumps({"id": 90071992547409000 + i, "city": ["Pune", "Goa"][i % 2], "mail": f"a{i}@example.test", "total": i * 1.5}) + "\n" for i in range(120))
r = json.load(u.urlopen(u.Request(U + "/orders/_bulk?refresh=true", b.encode(), {"content-type": "application/x-ndjson"}, method="POST"))); print("errors:", r["errors"])
