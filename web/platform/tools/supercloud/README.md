# Local Supercloud reader

The desktop host starts one reader for the configured project and stops it when the application exits.
It checks the housing portal every minute and the Storage file versions every five minutes.
Platform checks the local status every ten seconds and reads only changed snapshots.
The two readers operate independently. An error keeps the previous snapshot and its timestamp.

## Run locally

Use a private profile directory with `projects/<slug>.project.ifcx`. Serve its projects folder on the same
loopback origin as Platform. Keep the profile root and the credential file outside the web root.
The status files and parsed correspondence contain private project information. Restrict access to
the current user. Use a project-scoped read account.

Create a private JSON config outside the repository. Set `host` to the tenant hostname,
`credentials` to the absolute path of a file containing ERPNEXT_URL, ERPNEXT_API_KEY and ERPNEXT_API_SECRET,
`project` to the project ID, `room` to the Storage room ID, `title` to the name of both sources,
`localTitle` to the exact Platform project name and `slug` to its local filename stem.
Use one profile per binding.

Keep two mappings in that same private file so the reader can interpret local conventions.

- `portalTypes` maps each of `home`, `dossier`, `chat`, `update`, `report`, `reply`, `portal`, `choice` and
  `document` to its exact portal document type.
- `patterns` contains regular expressions. The `priceList`, `checklist` and `model` expressions match
  slash-separated Storage paths, case-insensitively. The model pattern needs a named capture
  for the build number, for example `/plots/(?P<number>[0-9]+)/`. The `optionCode` and `heading`
  expressions match the start of a schedule code and an unpriced group title respectively.

```sh
python -m pip install -r requirements.txt
python -B sync.py /path/to/config.json /path/to/profile --once
python -B sync.py /path/to/config.json /path/to/profile
```

Open the local Platform page with `?project=<slug>&tab=options&supercloud=<slug>`.
Use the same slug in both parameters. The credential file is read by the Python process only.

## Data boundaries

Only inbound traffic is supported. Local discussions, draft selections and replies remain in the project.
The catalogue shows Storage prices, checklists and previews over local option definitions.
Management and CSV exports use the local definitions and manual selections.
Submitted portal records are shown per home. A code is highlighted only if it matches one option
for that home. Unmapped choices remain available in the overview. Checklist quantities can be requests.

The Storage adapter expects the housing project folder layout, option PDF coordinates and spreadsheet
columns in archive.py. It reads email text and attachment names. It does not import attachment bodies,
global user chats or unlinked mailboxes. Historical local correspondence remains in the project.
A changed binding requires a fresh profile. Remove the private cache when decommissioning a profile.

Run `python -B test_sync.py` and `node ../supercloud.check.mjs` for offline checks.
