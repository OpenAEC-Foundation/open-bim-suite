"""Scope every query to the configured project or its verified home IDs."""
from html import unescape
import re


def number(value):
    text = str(value or "").strip()
    return str(int(text)) if text.isdecimal() else text


def plot_for(row, homes):
    ref = row.get("woning")
    by_number = number(row.get("bouwnummer"))
    if ref and (ref not in homes or (by_number and homes[ref] != by_number)):
        return None
    if ref:
        return homes[ref]
    if by_number:
        return by_number if by_number in homes.values() else None
    return ""


def text(value):
    return unescape(re.sub(r"<[^>]*>", "", re.sub(r"<(?:br|/p|/div)\s*/?>", "\n", value or "", flags=re.I))).strip()


def portal(api):
    docs = api.portal_types
    homes = {r["name"]: number(r["bouwnummer"]) for r in api.rows(docs["home"], "name bouwnummer")}
    if not homes or not all(homes.values()) or len(set(homes.values())) != len(homes):
        raise ValueError("Missing or duplicate build numbers")
    titles = {r["name"]: r["titel"] for r in api.rows(docs["dossier"], "name titel")}
    messages, choices = [], []
    tables = [
        (docs["chat"], "woning auteur_naam dossier tekst antwoord_op bijlage_naam bijlage", "Chat"),
        (docs["update"], "woning auteur_naam dossier tekst", "Update"),
        (docs["report"], "woning melder_naam onderwerp omschrijving status foto", "Report"),
        (docs["reply"], "woning auteur_naam melding tekst bijlage", "Reply"),
        (docs["portal"], "van_naam tekst bijlage", "Portal"),
    ]

    def append(row, kind, plot, title, body, parent="", author="", key=""):
        attachment = row.get("bijlage_naam") or (row.get("bijlage") or row.get("foto") or "").split("/")[-1]
        messages.append(dict(guid=kind + "/" + row["name"], type=kind, number=plot, author=author or "Supercloud",
                             title=title or kind, description=text(body) + ("\n" + attachment if attachment else ""),
                             date=row["creation"], status=row.get("status", ""), parent=parent, key=key))

    for doc, fields, kind in tables:
        for r in api.rows(doc, "name creation " + fields):
            plot = plot_for(r, homes)
            if plot is None:
                raise ValueError("Unknown home")
            parent = "Chat/" + r["antwoord_op"] if r.get("antwoord_op") else "Report/" + r["melding"] if r.get("melding") else ""
            append(r, kind, plot, r.get("onderwerp") or titles.get(r.get("dossier")),
                   r.get("tekst") or r.get("omschrijving"), parent,
                   r.get("auteur_naam") or r.get("melder_naam") or r.get("van_naam"))
    fields = "name creation reference_name subject sender content message_id"
    for doc, refs in [("Project", api.project), (docs["home"], ["in", list(homes)])]:
        for r in api.rows("Communication", fields, {"reference_doctype": doc, "reference_name": refs}):
            append(r, "Email", homes[r["reference_name"]] if doc != "Project" else "",
                   r["subject"], r["content"], author=r["sender"], key=r["message_id"])
    for r in api.rows(docs["choice"], "name modified woning bouwnummer keuze totaal"):
        choices.append(dict(id=r["name"], number=plot_for(r, homes), data=r["keuze"],
                            total=r["totaal"], date=r["modified"]))
    for r in api.rows(docs["document"], "name modified woning studio_keuze studio_details vervallen"):
        if not r["vervallen"] and (r["studio_keuze"] or r["studio_details"]):
            choices.append(dict(id=r["name"], number=plot_for(r, homes), data=r["studio_details"] or r["studio_keuze"],
                                date=r["modified"]))
    return dict(numbers=sorted(homes.values()), choices=choices, messages=messages)
