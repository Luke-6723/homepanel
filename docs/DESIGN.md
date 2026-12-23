# Interface design

Direction: a sidebar beside cards, dark by default. A light theme is available in
Settings.

The base components are copied from [coss ui](https://coss.com/ui) (MIT) into
`web/src/components/ui`, built on Base UI and Tailwind CSS. Change them there; they
are not a dependency that updates itself.

## Layout

- Desktop: the sidebar lists every area in groups. The current area has a tinted
  background. A count beside Overview shows open problems.
- Up to 760px wide: the sidebar becomes a bottom bar with Home, Storage, Docker,
  Shell and More. More opens the remaining areas.
- The page title names the area. The line below it states the situation, for
  example "3 things need attention".
- Settings for a thing sit beside that thing, not only under Settings.

## Parts of a page

Shared parts are in `web/src/components`. Use them before writing new markup.

| Need | Part |
|---|---|
| A part of a page | `Section`: a card with a title, a description and its main action |
| Records | `Table` in a card, reaching the card's edges |
| Actions on one record | The "..." menu of its row, `ActionMenu` |
| A form that adds or edits a record | `FormDialog` |
| A form that is always there | `FormCard` |
| A question before something is lost | `ConfirmDialog` |
| A state, for example Running | `Badge`, always with a word |
| Data that is still loading | `ResourceView` with a `skeleton` |
| An empty list | `EmptyState` |
| A situation that needs attention | `Notice` |
| An action that failed | `ErrorNotice`, beside the action |

One primary button per section. A dialog gives the focus back to the button that
opened it. When that button is gone, the section's heading takes the focus.

Nothing may move when data arrives. `ResourceView` remembers how high each part was, until
the tab closes, and gives its skeleton the same height. `PageTitle` has `isLoading` for the
line below the title.

## Style

- Text is Inter, 15px, bundled with the panel and never loaded from another site.
  Fields use 16px on phones, so that the browser does not zoom in. Table headings,
  badges and other small labels are 12px. Logs and commands use a monospace font.
- Buttons and fields are 36px high, small buttons in rows are lower. Fields are
  44px high on phones.
- Colours, corners and heights are variables at the top of `web/src/styles.css`,
  for both themes. Components use the variables, never a colour of their own.
- `web/src/elements.css` styles plain text, links and form fields. An area has its
  own stylesheet only for what the utilities cannot do, such as charts.
- No inline `<style>` elements: the content security policy blocks them.
