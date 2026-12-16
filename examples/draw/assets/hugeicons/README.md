# The bench's marks, exactly as Hugeicons ships them

Five files from [`@hugeicons/static`](https://www.npmjs.com/package/@hugeicons/static) 0.1.5
(MIT, © Hugeicons), **byte-for-byte unmodified** — `stroke="#141B34"`, `stroke-width="1.5"`, the set's
own round caps and joins, its 24-unit `viewBox`. Nothing here has been re-typed, re-expressed or
re-scaled: a difference between what the bench paints and what these files say is an engine defect, and
that is the point of the directory.

| File | Mark | Action in the chrome |
| :--- | :--- | :--- |
| `plus-sign.svg` | a plus | zoom in |
| `minus-sign.svg` | a minus | zoom out |
| `center-focus.svg` | brackets around a ring | recentre the camera |
| `delete-02.svg` | a bin | clear the board |
| `shapes.svg` | a four-point shape | open the shape picker |

To refresh them, unpack the package and copy the files over — never hand-edit:

```bash
curl -sSL https://registry.npmjs.org/@hugeicons/static/-/static-0.1.5.tgz | tar xz
cp package/icons/{plus-sign,minus-sign,center-focus,delete-02,shapes}.svg .
```

The ink is the file's own (`#141B34`), not the theme's, because these documents state a colour rather
than `currentColor`. A mark that should follow the theme is a file that says `currentColor` — the
element's `tint` is what that resolves to.
