"""Convert only the project mail, public options sheets and plot-specific kitchen quotes."""
import datetime
import email.policy
import hashlib
import io
import re
from email.utils import parsedate_to_datetime
from uuid import uuid5, NAMESPACE_URL

import olefile
import openpyxl
import pymupdf


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()[:20]


def read_mail(item, data):
    if item["ext"] == ".eml":
        header = email.message_from_bytes(data, policy=email.policy.default)
        part = header.get_body(preferencelist=("plain", "html"))
        body = part.get_content() if part else ""
        if part and part.get_content_type() == "text/html":
            body = re.sub("<[^>]+>", "", body)
        fields = {"0037": "Subject", "0C1A": "From", "0E04": "To", "0E03": "Cc", "1035": "Message-ID"}
        values = {key: str(header.get(name, "")) for key, name in fields.items()}
        names = [a.get_filename() for a in header.iter_attachments() if a.get_filename()]
        props = b""
    else:
        with olefile.OleFileIO(io.BytesIO(data)) as ole:
            def read(key):
                return ole.openstream(key).read().decode("utf-16le", errors="replace").strip("\x00 \r\n") if ole.exists(key) else ""
            values = {k: read("__substg1.0_" + k + "001F") for k in
                      ("007D", "0037", "0C1A", "0042", "0E04", "0E03", "1035", "1042", "1000")}
            header = email.message_from_string(values["007D"], policy=email.policy.default)
            body = values["1000"]
            names = [read(s) for s in ole.listdir() if len(s) == 2 and s[0].startswith("__attach")
                     and s[1] == "__substg1.0_3707001F"]
            props = ole.openstream("__properties_version1.0").read()
    date = ""
    try:
        date = parsedate_to_datetime(str(header["Date"])).isoformat()
    except (ValueError, TypeError, OverflowError):
        for i in range(32, len(props) - 15, 16):
            if props[i:i+4] in (bytes.fromhex("40003900"), bytes.fromhex("40000e0e")):
                date = (datetime.datetime(1601, 1, 1, tzinfo=datetime.timezone.utc) + datetime.timedelta(
                    microseconds=int.from_bytes(props[i+8:i+16], "little") // 10)).isoformat()
                break
    subject = values["0037"]
    author = values["0C1A"] or values.get("0042", "")
    fields = [("To", values["0E04"]), ("Cc", values["0E03"]), ("Attachment names", ", ".join(names))]
    desc = "\n".join(label + " · " + value for label, value in fields if value) + "\n\n" + body.replace("\r\n", "\n").replace("\r", "\n")
    mid = values["1035"] or hashlib.sha256((subject+desc+author+date).encode()).hexdigest()
    parents = [values.get("1042"), str(header.get("In-Reply-To", "")), *reversed(re.findall("<[^>]+>", str(header.get("References", ""))))]
    return dict(guid=str(uuid5(NAMESPACE_URL, mid)), type="Email", title=subject, author=author, date=date,
                description=desc.strip(), parents=parents, comments=[], source=dict(kind="email", messageId=mid, paths=[item["path"]]))


def normal(label):
    return re.sub(r"[^A-Z0-9.]", "", label.upper().replace("TYPE", ""))


def price_list(item, data, patterns):
    match = re.search(r"type (.+?)(?: Afbouw| \()", item["naam"], re.I)
    if not match:
        return None
    phase = "Afbouw" if "Afbouw" in item["naam"] else "Ruwbouw"
    options = []
    active, group = None, ""
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        for index, page in enumerate(doc):
            lines = [(round(line["bbox"][1]), round(line["bbox"][0]), "".join(s["text"] for s in line["spans"]).strip())
                     for block in page.get_text("dict", flags=0)["blocks"] for line in block.get("lines", [])
                     if line["bbox"][1] < 785 and (index or line["bbox"][1] > 500)]
            for y, x, text in sorted(lines):
                if not text:
                    continue
                if 40 <= x < 90 and re.match(patterns["optionCode"], text):
                    title = next((v for a, b, v in lines if abs(a-y) <= 2 and 108 <= b <= 122), "")
                    price = next((v for a, b, v in lines if abs(a-y) <= 2 and b >= 465), "")
                    active = dict(id="opt-" + digest(item["name"] + str(index) + str(y) + text),
                                  code=text, name=title or text, description="", group=phase + " · " + group,
                                  page=index+1, phase=phase)
                    if price:
                        active["price"] = ("€ " if re.search(r"\d", price) else "") + price
                    if price or not re.match(patterns["heading"], title):
                        options.append(active)
                elif 40 <= x <= 50:
                    group, active = text, None
                elif 107 <= x < 450 and active and text != active["name"] and text.strip("*"):
                    active["description"] = (active["description"] + " " + text).strip()
    if not options:
        raise ValueError("Unrecognised price list")
    return dict(type="type-"+normal(match[1]), phase=phase, options=options)


def checklist(data):
    book = openpyxl.load_workbook(io.BytesIO(data), read_only=True, data_only=True)
    try:
        rows = list(book.worksheets[0].values)
    finally:
        book.close()
    columns = {i: str(int(v.split("/")[0])) for i, v in enumerate(rows[6]) if isinstance(v, str) and "/TYPE" in v}
    if not columns:
        raise ValueError("Unrecognised checklist")
    return [dict(type="type-"+normal(row[0]), code=row[3]+"."+row[4], name=row[5],
                 quantities={n: row[i] for i, n in columns.items() if row[i]}) for row in rows[7:] if row[0]]


def parse(item, data, patterns):
    if item["ext"] in (".eml", ".msg"):
        return read_mail(item, data)
    if item["ext"] == ".xlsx":
        return checklist(data)
    if item["ext"] == ".pdf":
        return price_list(item, data, patterns)
    if b"IFCPROJECT" not in data:
        raise ValueError("Invalid model")
    number = item["number"]
    return dict(number=str(int(number)), name="Kitchen quote · " + number, group="Kitchen",
                description="IFC · %d furnishings" % data.count(b"=IFCFURNISHINGELEMENT("))
