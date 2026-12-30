#!/usr/bin/env python3
"""Exercise every tool against a REAL Warracker, then remove everything it created.

Usage: WARRACKER_URL=... WARRACKER_USERNAME=... WARRACKER_PASSWORD_FILE=... \
       tests/live.py path/to/warracker-mcp
It creates its own records and a tag, never touches existing ones, and checks
at the end that warranties and tags are the same as before.
"""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

PHOTO_URL = "https://www.python.org/static/img/python-logo.png"
PDF = (b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n"
       b"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n")
PNG = bytes.fromhex("89504e470d0a1a0a0000000d4948445200000001000000010806000000 1f15c489"
                    "0000000d4944415478da63fccfc0f01f0005050201d2a1c8a70000000049454e44ae426082".replace(" ", ""))

files = Path(tempfile.mkdtemp(prefix="wmcp-live-"))
for name, data in {"invoice.pdf": PDF, "manual.pdf": PDF, "photo.png": PNG, "other.pdf": PDF, "claim.pdf": PDF}.items():
    (files / name).write_bytes(data)

# OCR needs a readable document; point LIVE_OCR_IMAGE at a photo of a receipt.
ocr_image = os.environ.get("LIVE_OCR_IMAGE")
if ocr_image:
    (files / "receipt.jpg").write_bytes(Path(ocr_image).read_bytes())
server = subprocess.Popen([sys.argv[1]], env={**os.environ, "WARRACKER_FILES_DIR": str(files)},
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
counter = 0
used, results = set(), []


def rpc(method, params=None):
    global counter
    counter += 1
    server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": counter, "method": method, "params": params or {}}) + "\n")
    server.stdin.flush()
    while True:
        reply = json.loads(server.stdout.readline())
        if reply.get("id") == counter:
            return reply


def tool(name, /, **args):
    used.add(name)
    reply = rpc("tools/call", {"name": name, "arguments": args})
    if "error" in reply:
        raise RuntimeError(reply["error"]["message"])
    out = reply["result"]["content"][0]["text"]
    if reply["result"].get("isError"):
        raise RuntimeError(out)
    try:
        return json.loads(out)
    except ValueError:
        return out


def check(label, action):
    try:
        action()
        results.append((label, "OK", ""))
    except Exception as error:  # report every failure, keep going so cleanup runs
        results.append((label, "BLAD", str(error)[:200]))


def expect(condition, text="unexpected result"):
    if not condition:
        raise AssertionError(text)


def rejected(name, /, **args):
    try:
        tool(name, **args)
    except RuntimeError:
        return
    raise AssertionError("should have been rejected")


def state():
    ids = [w["id"] for w in tool("list_warranties", include_archived=True)]
    return {"warranties": sorted((tool("get_warranty", warranty_id=i)["warranty"] for i in ids), key=lambda w: w["id"]),
            "tags": sorted(tool("list_tags"), key=lambda t: t["id"])}


def get(i):
    return tool("get_warranty", warranty_id=i)


rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "live", "version": "1"}})
server.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
server.stdin.flush()
all_tools = {t["name"] for t in rpc("tools/list")["result"]["tools"]}
before = state()
ids, tag_ids, claim_ids = [], [], []
NAME = f"TEST-mcp {int(time.time())}"
try:
    def make_tag():
        tag_ids.append(tool("create_tag", name=NAME, color="#112233")["id"])
    check("create_tag", make_tag)
    check("update_tag", lambda: tool("update_tag", tag_id=tag_ids[0], name=NAME + " b", color="#445566"))
    check("update_tag bez koloru", lambda: (tool("update_tag", tag_id=tag_ids[0], name=NAME),
                                             expect(any(t["name"] == NAME and t["color"] == "#445566" for t in tool("list_tags")))))

    def add():
        ids.append(tool("add_warranty", product_name=NAME, purchase_date="2026-01-15", warranty_years=3,
                        vendor="Test", purchase_price=12.5, currency="pln", model_number="M1",
                        serial_numbers=["S1", "S2"], warranty_type="Standard", notes="notatka",
                        product_url="https://example.com/p", tag_ids=tag_ids, invoice_file="invoice.pdf",
                        manual_file="manual.pdf", photo_file="photo.png", other_file="other.pdf")["id"])
        w = get(ids[0])["warranty"]
        expect(w["expiration_date"] == "2029-01-15" and w["currency"] == "PLN", "dates/currency")
        expect(all(w[f"{k}_path"] for k in ("invoice", "manual", "product_photo", "other_document")), "files")
        expect(sorted(w["serial_numbers"]) == ["S1", "S2"] and len(w["tags"]) == 1, "serials/tags")
    check("add_warranty (wszystkie pola i 4 pliki)", add)
    wid = ids[0]

    def lifetime():
        ids.append(tool("add_warranty", product_name=NAME + " life", purchase_date="2026-01-15", is_lifetime=True)["id"])
        expect(get(ids[-1])["warranty"]["is_lifetime"])
    check("add_warranty dozywotnia", lifetime)

    def exact():
        ids.append(tool("add_warranty", product_name=NAME + " data", purchase_date="2026-01-15",
                        expiration_date="2031-05-05", invoice_url="https://example.com/i", photo_url=PHOTO_URL)["id"])
        w = get(ids[-1])["warranty"]
        expect(w["expiration_date"] == "2031-05-05" and w["invoice_url"], "exact date/url")
        expect(w["product_photo_path"], "photo_url not downloaded")
        tool("update_warranty", warranty_id=ids[-1], vendor="X")
        expect(get(ids[-1])["warranty"]["expiration_date"] == "2031-05-05", "exact date lost on update")
    check("add_warranty z data, linkiem i photo_url", exact)

    check("list_warranties (szukaj, tag, status)", lambda: (
        expect(len(tool("list_warranties", search=NAME)) == len(ids)),
        expect([w["id"] for w in tool("list_warranties", search="S2", tag=NAME)] == [wid]),
        expect(any(w["id"] == ids[1] for w in tool("list_warranties", status="lifetime"))),
        expect(all(w["status"] == "expired" for w in tool("list_warranties", status="expired"))),
        tool("list_warranties", status="expiring", soon_days=3650)))

    def update_keeps():
        tool("update_warranty", warranty_id=wid, vendor="Inny")
        w = get(wid)["warranty"]
        expect(w["vendor"] == "Inny" and w["notes"] == "notatka" and w["model_number"] == "M1", "fields lost")
        expect(sorted(w["serial_numbers"]) == ["S1", "S2"] and len(w["tags"]) == 1, "serials/tags lost")
        expect(w["expiration_date"] == "2029-01-15" and w["invoice_path"] and w["purchase_price"] == 12.5, "lost")
    check("update_warranty zachowuje reszte", update_keeps)

    def update_more():
        tool("update_warranty", warranty_id=wid, warranty_years=4, expiry_change_reason="test",
             manual_url="https://example.com/m", other_document_url="https://example.com/o")
        d = get(wid)
        expect(d["warranty"]["expiration_date"] == "2030-01-15" and d["expiry_history"], "expiry/history")
    check("update_warranty termin, powod, linki", update_more)

    check("download_file (4 rodzaje)", lambda: [expect(Path(tool("download_file", warranty_id=wid, kind=k)).stat().st_size > 0)
                                                for k in ("invoice", "manual", "product_photo", "other_document")])
    for fmt in ("pdf", "xlsx", "csv", "zip"):
        check(f"export_warranty {fmt}", lambda: expect(Path(tool("export_warranty", warranty_id=wid, format=fmt)).stat().st_size > 0))

    def archive():
        tool("set_archived", warranty_id=wid)
        expect(wid not in [w["id"] for w in tool("list_warranties")])
        tool("set_archived", warranty_id=wid, archived=False)
        expect(wid in [w["id"] for w in tool("list_warranties")])
    check("set_archived i przywrocenie", archive)

    def void():
        tool("set_voided", warranty_id=wid)
        expect(wid in [w["id"] for w in tool("list_warranties", status="voided")])
        tool("set_voided", warranty_id=wid, voided=False)
        expect(wid not in [w["id"] for w in tool("list_warranties", status="voided")])
    check("set_voided i przywrocenie", void)

    def notes():
        tool("add_note", warranty_id=wid, text="wpis testowy")
        entry = get(wid)["note_entries"][0]["id"]
        tool("delete_note", warranty_id=wid, entry_id=entry)
        expect(not get(wid)["note_entries"])
    check("add_note i delete_note", notes)

    def add_claim():
        claim_ids.append(tool("add_claim", warranty_id=wid, claim_date="2026-03-01", description="opis",
                              claim_number="C1")["id"])
    check("add_claim", add_claim)

    def update_claim():
        tool("update_claim", warranty_id=wid, claim_id=claim_ids[0], status="In Progress")
        c = get(wid)["claims"][0]
        expect(c["status"] == "In Progress" and c["description"] == "opis" and c["claim_number"] == "C1", str(c))
        expect(str(c["claim_date"]).startswith("2026-03-01"), "claim date changed")
    check("update_claim zachowuje reszte", update_claim)

    def documents():
        doc = tool("add_claim_document", warranty_id=wid, claim_id=claim_ids[0], file="claim.pdf")["id"]
        expect([d["id"] for d in tool("list_claim_documents", warranty_id=wid, claim_id=claim_ids[0])] == [doc])
        tool("delete_claim_document", warranty_id=wid, claim_id=claim_ids[0], document_id=doc)
        expect(not tool("list_claim_documents", warranty_id=wid, claim_id=claim_ids[0]))
    check("dokumenty reklamacji: dodaj, lista, usun", documents)
    check("delete_claim", lambda: (tool("delete_claim", warranty_id=wid, claim_id=claim_ids[0]),
                                   expect(not get(wid)["claims"])))

    def remove_files():
        tool("update_warranty", warranty_id=wid, remove_files=["invoice", "manual", "product_photo", "other_document"])
        w = get(wid)["warranty"]
        expect(not any(w[f"{k}_path"] for k in ("invoice", "manual", "product_photo", "other_document")), "still there")
    check("update_warranty usuwa pliki", remove_files)

    check("get_statistics", lambda: expect("total" in tool("get_statistics")))
    if ocr_image:
        check("scan_invoice (OCR)", lambda: expect(tool("scan_invoice", invoice_file="receipt.jpg")))
    check("odmowa: plik spoza katalogu", lambda: rejected("scan_invoice", invoice_file="/etc/hosts"))
    check("odmowa: zla nazwa przy usuwaniu", lambda: rejected("delete_warranty", warranty_id=wid, confirm_product_name="zla"))
    check("odmowa: zla nazwa tagu", lambda: rejected("delete_tag", tag_id=tag_ids[0], confirm_name="zla"))
finally:
    for i in list(ids):
        check(f"delete_warranty {i}", lambda: tool("delete_warranty", warranty_id=i,
                                                    confirm_product_name=get(i)["warranty"]["product_name"]))
    for t in tag_ids:
        check("delete_tag", lambda: tool("delete_tag", tag_id=t, confirm_name=NAME))
    after = state()
    check("stan taki jak przed testami", lambda: expect(before == after, "DIFFERENT STATE"))
    server.kill()

for label, outcome, detail in results:
    print(f"{outcome:5} {label}" + (f"  -> {detail}" if detail else ""))
print("narzedzia sprawdzone:", len(used), "z", len(all_tools), "pominiete:", sorted(all_tools - used))
print("przed:", len(before["warranties"]), "gwarancji,", len(before["tags"]), "tagow; po:",
      len(after["warranties"]), "i", len(after["tags"]))
print("pliki robocze:", files)
