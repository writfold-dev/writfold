#!/usr/bin/env python3
"""Spike for #1285: a hook's view of the index without the write lock.

    view_spike.py INDEX.sqlite

Opens the stored index read-only and puts TEMP views named `claims` and
`records` in front of the stored tables. SQLite resolves an unqualified table
name in the temp schema first, so a gatherer's SQL reads the view unchanged.
The view is: the stored claims of the files that did not change, plus the
changed files' own claims (here typed in by hand; in the product they are
derived in memory by the code a rebuild uses).

It shows three cases for the id of a run and prints the query plan. It is not
the product view: `records` here is min(path) over claims only, without the
project synthesis that follows it in Phase B, which the product view must make
with the same statements.
"""
import sqlite3
import sys
import time

index = sys.argv[1]
c = sqlite3.connect("file:%s?mode=ro" % index, uri=True)
run = c.execute("select id from records where kind='run' limit 1").fetchone()[0]
cols = "id, kind, path, line, title, status, project, created, updated, summary, extra"
c.executescript("""
CREATE TEMP TABLE changed(path TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TEMP TABLE d_claims(path TEXT PRIMARY KEY, id TEXT NOT NULL, kind TEXT NOT NULL,
  line INTEGER NOT NULL, title TEXT, status TEXT, project TEXT, created TEXT, updated TEXT,
  summary TEXT, extra TEXT NOT NULL);
CREATE INDEX temp.d_claims_id ON d_claims(id, path);
CREATE TEMP VIEW claims AS
  SELECT path, id, kind, line, title, status, project, created, updated, summary, extra
    FROM main.claims WHERE path NOT IN (SELECT path FROM temp.changed)
  UNION ALL
  SELECT path, id, kind, line, title, status, project, created, updated, summary, extra
    FROM temp.d_claims;
""")
c.execute("CREATE TEMP VIEW records AS SELECT %s FROM temp.claims c "
          "WHERE c.path = (SELECT min(path) FROM temp.claims WHERE id = c.id)" % cols)
query = "SELECT %s FROM records WHERE id = ?1" % cols


def show(tag):
    began = time.perf_counter()
    for _ in range(200):
        row = c.execute(query, (run,)).fetchone()
    each = (time.perf_counter() - began) / 200 * 1e6
    print("%-46s kind=%s path=%s (%.0f us)" % (tag, row and row[1], row and row[2], each))


show("nothing changed")
for step in c.execute("EXPLAIN QUERY PLAN " + query, (run,)):
    print("   plan:", step[3])
c.execute("INSERT INTO temp.changed VALUES ('notes/large.md')")
c.execute("INSERT INTO temp.d_claims VALUES ('notes/large.md','doc:notes/large.md','doc',1,"
          "'large',NULL,NULL,NULL,NULL,NULL,'{}')")
show("a changed file that claims another id")
c.execute("INSERT INTO temp.changed VALUES ('decisions/0001-takes-the-id.md')")
c.execute("INSERT INTO temp.d_claims VALUES ('decisions/0001-takes-the-id.md',?1,'decision',1,"
          "'takes the id',NULL,NULL,NULL,NULL,NULL,'{}')", (run,))
show("a new file at a lower path claims the run's id")
c.execute("DELETE FROM temp.d_claims WHERE path LIKE 'decisions/%'")
c.execute("INSERT INTO temp.changed SELECT path FROM main.claims WHERE id=?1", (run,))
show("the run's manifest is gone")
