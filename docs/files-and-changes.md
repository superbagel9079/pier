# Files and changes

This page explains how to browse, read and edit the project's files in Pier, and how to review what Pi changed.

- [The right column](#the-right-column)
- [Browse the files](#browse-the-files)
- [Open a file](#open-a-file)
- [Edit and save](#edit-and-save)
- [When the file changes on disk](#when-the-file-changes-on-disk)
- [What opens, and what does not](#what-opens-and-what-does-not)
- [Word, Excel, PowerPoint and PDF](#word-excel-powerpoint-and-pdf)
- [The Changes tab](#the-changes-tab)
- [Review the changes](#review-the-changes)
- [Leave Pi a note on a line](#leave-pi-a-note-on-a-line)
- [How to read a change](#how-to-read-a-change)

## The right column

The right column has five tabs:

| Tab | What it shows |
| --- | --- |
| **Overview** | Requests that wait for you, agents at work, how full Pi's context is, what the conversation cost, and what Pi's extensions report |
| **Changes** | The files Pi wrote or edited in this conversation, with their number |
| **Files** | The project's files |
| **Restore** | See [Restore points](restore-points.md) |
| **Git** | See [Git](git.md) |

It shows by default when the window is at least 1100 points wide. The button at the top right shows or hides it. Drag its edge to change its width, from 300 to 560 points (240 to 400 in a narrower window). When there is no room for their names, the tabs are icons.

In **Overview**, the part **Extensions** shows only when there is something to say: the state that an extension you installed reports, and **Pi's output**, the last line of Pi's error output. Point at that line to read the ones before it. A sign-in under way and the offer to go on in [a repository Pi cloned](conversations.md#when-pi-clones-a-repository) also show in this column.

## Browse the files

Open the **Files** tab. Folders come first. Click a folder to unfold it, and a file to open it. The list is read again every 2 seconds.

A file changed in this conversation shows the lines added and removed, **changed** when Pier does not have the details, or **by** and the name of the agent that changed it. A folder that contains one has a dot.

**To find a file**, type part of its name in **Find a file**. Pier searches the whole project and shows up to 200 results, the closest folders first. It stops looking after 300,000 names. It searches names only, not the text in the files.

A name too long for its place is cut in its middle, here and in the tabs, so that `report-…-v1.docx` and `report-…-v2.docx` do not look the same.

**To see hidden files**, click the eye. Hidden means: names that start with a dot, files that Windows marks as hidden or system, and the folders `.git`, `node_modules`, `target` and `__pycache__`.

Pier cannot create, rename, move or delete a file from this list. Use Windows for that, or ask Pi.

A conversation without a folder has no files to show.

## Open a file

You can open a file:

- from the **Files** tab;
- from the **Changes** tab or the **Git** tab;
- from an answer: a file name that exists in the project is a link. If the answer gives a line (`src/main.rs:42`), the file opens at that line. A name with spaces is not a link.

![A Rust file open in Pier with line numbers and colours, the buttons Source and Changes, Save, and three icons.](images/file-source.jpg)

The file takes a tab of its own beside the conversations. At its top:

| Control | What it does |
| --- | --- |
| **Preview** | A Markdown file with its layout. Only for `.md`, `.markdown` and `.mdx` files, which open this way. The settings on top of the file (`title: …` between two lines of `---`) show in **Source** only. |
| **Source** | The text, to read and edit |
| **Changes** | What Pi and you changed in this file, in this conversation |
| **Save** | Saves your edits (Ctrl+S). It shows **Saved** for a moment. |
| **Wrap lines** icon | In **Source** only. Folds long lines to the width, or not. The same setting for all files, on by default. A file with a line over 10,000 bytes is always folded. |
| Round arrow icon | **Read it again from disk (your unsaved edits are lost)** |
| Folder icon | **Open with the system's app** |

Press Ctrl+F to search in the file. Escape works in steps: it leaves the text if the cursor is in it, then closes the search, then goes back to the conversation. Ctrl+W closes the file.

Colours are shown for Rust, Python, JavaScript and TypeScript, JSON, TOML, YAML, SQL, shell, PowerShell and batch scripts, Markdown, and the languages close to C: C, C++, C#, Java, Go, Kotlin, Swift, Dart and PHP. Other text files open without colours.

**Open with the system's app** opens the file in the program Windows has for it. A file that would run when opened (a program or a script) is shown in its folder in Explorer instead.

A request from Pi still shows above an open file, so you can answer it there.

## Edit and save

1. Open the file and choose **Source**.
2. Make your changes.
3. Press Ctrl+S or click **Save**.

Pier does not save by itself. Pi reads the file on the disk, so it does not see edits you have not saved.

Details:

- Line endings are kept: a Windows file stays a Windows file. A file with mixed endings is not made uniform.
- If the file is a link, the file it leads to is written.
- If the file was deleted meanwhile, saving creates it again.
- If it cannot be saved, Pier says "Not saved:" with the reason, and keeps your edits.

If you close a file with edits not saved, Pier asks: **Save**, **Don't save** or **Cancel**. If you close Pier, it asks for all of them at once: **Save all**, **Don't save** or **Cancel**. If one cannot be saved, Pier stays open and shows it.

## When the file changes on disk

Pier looks at the open file every second.

- If you have no unsaved edits, it shows the new version.
- If you have, it says "Pi or another program changed this file." and asks you to choose:

| Button | What it does |
| --- | --- |
| **Keep mine** | Saves your version over theirs |
| **Load theirs** | Shows the version on disk. Your edits are lost. |

Until you choose, saving does not overwrite the other version. Pier does not merge the two.

## What opens, and what does not

| Kind of file | In Pier |
| --- | --- |
| Text and code, UTF-8 | Shown and edited, up to 4 MB |
| PNG, JPG, GIF, WebP, BMP and SVG pictures | Shown, up to 32 MB. Not edited. Of a moving GIF, the first picture shows. A picture over 8,192 pixels on a side is shown smaller. An SVG cannot load other files or web addresses. |
| Text in another encoding | Not opened ("Not UTF-8 text.") |
| Word, Excel and PowerPoint | Shown and edited, up to 200 MB. See [below](#word-excel-powerpoint-and-pdf) |
| PDF | Shown, up to 200 MB. See [below](#word-excel-powerpoint-and-pdf) |
| Any other file that is not text | Not opened ("Not a text file.") |
| Text over 4 MB | Not opened ("Too big to open here") |

When a file does not open, Pier offers **Open with the system's app**.

Pier opens only files inside the project folder. A link in the project that leads outside is not followed.

## Word, Excel, PowerPoint and PDF

Pier shows these files, and you can change Word, Excel and PowerPoint files in it. Pi can read them all, and make new ones. Pier does the work on your computer, and Microsoft Office is not needed. The text Pi reads goes to the provider of your model, as with any file.

### See and change one in Pier

Open it as any other file: in the **Files** tab, or by clicking its name in the conversation. When Pi makes it again, the new version shows by itself, at the same place.

![An Excel file open in Pier: the letters of the columns, the numbers of the rows, nine cells selected, what the first one holds above them, and a tab for each sheet.](images/document-excel.jpg)

| Kind | What shows |
| --- | --- |
| PDF | Its pages, in the same reader as Microsoft Edge |
| PowerPoint | Its slides, one under the other: texts, pictures, tables, shapes and colours. A chart or a drawing shows as a grey box with its name. |
| Excel | A tab for each sheet, with the values, number formats, colours and column widths |
| Word | Its pages, with their margins, headers, footers, page numbers, footnotes, columns, tables and pictures. A chart shows as a grey box with its name. |

![A presentation open in Pier: the number of the slide and the zoom at the top, a slide with a picture and one with a table.](images/document-powerpoint.jpg)

**Copy all the text**, at the top, copies the text of the whole document, the same Pi reads.

What you change is saved with **Save** or Ctrl+S. Only what you changed is written again: the rest of the file stays as it was, even what Pier does not show. If Pi or another program changed the file meanwhile, Pier asks which version to keep.

**Word.** Click in the page and type. The bar above the page has the style, the font, the size, bold, italic, underline, strikethrough, the colours, the alignment, the lists the file has, and undo and redo. In a table, one more button adds or removes rows, and Tab in the last cell adds a row. Ctrl+Enter starts a new page. Ctrl+F searches. Hold Ctrl and click a link to open it. Not changed here:

- headers, footers, footnotes, equations, text boxes and pictures;
- a table of contents: Word makes it again when you ask it to;
- what you paste comes as text, in the look of the place where it goes.

A field tied to the file's properties, such as the title on a cover page, is no longer tied once you change it here. A file with a digital signature is shown but not saved: a change would break the signature.

**PowerPoint.** Click a text, in a box or a table, and type. Enter starts a new point, Shift+Enter a new line. Select words, then Ctrl+B, Ctrl+I or Ctrl+U. Escape ends. An empty title or text says "Click to add…" under the pointer. The **−** and **+** at the top, or Ctrl and the wheel, change the zoom. Slides, shapes and pictures are not added, moved or removed here.

**Excel.** Click a cell and type: what you type replaces what it held. A double click or F2 changes what is there. The line above the grid shows the whole content, with the formula, and can be typed in too. Enter goes down, Tab goes right, Escape cancels. The tabs under the grid show the other sheets: Save saves them all.

- Numbers, dates and formulas are typed as in your Excel: `1 234,5`, `28/12/2026`, `=SOMME(A1:A9)` or `=SUM(A1:A9)`. Start with `'` to keep a number as text.
- The results of the formulas follow as you type. A result Pier cannot work out stays pale: Excel works it out when it opens the file.
- Drag to select, then Ctrl+C, Ctrl+X and Ctrl+V. A table copied from Excel or from a web page goes in cell by cell. Cells you cut take their formulas with them: what read them still does, at their new place.
- Dates are read in the order set in Windows: `3/4/2026` is 3 April in France, 4 March in the United States.
- **Rows and columns.** Right-click a number, a letter or a cell: **Insert 1 row above**, **Insert 1 column before**, **Delete 1 row**… Select several first to do them all. The formulas of every sheet follow, and Ctrl+Z takes it back. Pier says no, and why, when it cannot do it without harm to the file: a pivot table in the sheet, the heading of a table, a protected sheet…
- **Widths.** Drag the edge between two letters. Two clicks there fit the column to what it holds.
- **Point at cells.** While you write a formula, click a cell, drag over several, or click a letter or a number: its name goes in the formula. This works in another sheet too: click its tab, then the cell. Enter comes back to where you were writing. What the formula reads has a thin outline.
- **Find.** Ctrl+F searches all the sheets, in what the cells show and in their formulas. Enter goes to the next one, Shift+Enter to the one before. It works in a PowerPoint file too.
- Hidden rows and columns stay hidden, those of a filter too. Pier does not write in them.
- Not changed here: hidden sheets, locked cells, array formulas, the headings and totals of a table, colours, row heights, charts and pictures.

**PDF.** Select text with the mouse, and copy it with Ctrl+C. The buttons beside the file's name search it (also Ctrl+F or F3), print it and change the zoom (also Ctrl and the wheel). Type a number in **Page**, then Enter, to go to that page. The field does not follow as you scroll. The file itself is not changed: what you type in a form is not kept when you close it, nor when you go to a page by its number. When the file is made again, it shows from its first page.

The lines of a Word page can end at other words than in Word when a font of the file is not on your computer.

### Have Pi read or make one

**To have Pi read one**, name it in your message, for example with [@](message-box.md#name-a-file-with-): "Sum up @report.pdf".

**To have Pi make one**, ask for it: "Make a Word report of these results in `report.docx`". Pi writes the text in a Markdown file, then uses the tool `make_document`, which makes the document from it. To change the document, ask Pi: it edits the Markdown file and makes the document again. Pi then sends only what changes, which costs fewer tokens than writing the whole text again. You can also edit the Markdown file yourself.

| Kind | Pi reads | Pi makes |
| --- | --- | --- |
| Word | `.docx`, `.docm`, `.dotx` | `.docx` |
| Excel | `.xlsx`, `.xlsm`, `.xltx` | `.xlsx`, from tables, or from a `.csv` or `.tsv` file |
| PowerPoint | `.pptx`, `.pptm`, `.potx`, `.ppsx` | `.pptx` |
| PDF | `.pdf` | `.pdf`, printed by WebView2 |

What Pi reads is text only:

- Pictures inside a document are not given to Pi. In a presentation, it reads that one is there.
- Word: the text and the tables, with the footnotes in brackets where they are called.
- Excel: each sheet as lines of values, with the first 30 formulas of the sheet.
- PowerPoint: the slides in order, with the speaker's notes.
- PDF: the text of each page. On a scanned page, Windows recognises the letters, for 40 pages at most.
- A long document comes in parts of 2,000 lines or 50,000 characters at most. Pi asks for the next part if it needs it.

How the Markdown file makes the document:

| To get | Write |
| --- | --- |
| A slide | `## Title`, then its text. `# Title` opens a part of the presentation, `###` starts a column, `---` starts a slide |
| A sheet | `## Name`, then a table or a `csv` code block. A value that starts with `=` is a formula |
| A picture | `![caption](file.png)`: PNG, JPEG or BMP, from your computer only |
| A new page | `\newpage` on a line of its own |
| The look | At the top of the file, between two lines `---`: `title`, `subtitle`, `author`, `date`, `accent` (a colour, `#2F5D8C` by default), `font` (Calibri by default), `landscape: true`, `paper: letter` |

Limits:

- A document over 200 MB is not read, nor one protected with a password, nor the formats of before 2007 (`.doc`, `.xls`, `.ppt`).
- Making a document again from its Markdown file replaces the whole file: what you changed in it is lost. Pier asks before.
- A document made from Markdown does not follow a template of your company, and has no chart and no speaker's notes.
- Pier works out the usual formulas (sums, averages, `IF`, `COUNTIF`…) and shows the others as they are written. Excel works them all out when it opens the file.
- In a sheet to make, a decimal has a point: `2,50` stays words, and Pi is told. Amounts in €, $ or £ can have either: `2,40 €` is an amount. `1.500 €` could be 1500 or 1.5: it stays words, and Pi is told.
- A table in Word has 63 columns at most.
- When something could not go in, Pi is told, for example a missing picture or a slide that holds too much.

Making a document asks first, as any change: see [Modes](approvals.md#modes). The **Changes** tab then shows [what changed in it](#what-changed-in-a-document).

## The Changes tab

This tab lists the files that Pi wrote or edited in this conversation, with the lines added and removed.

![The Changes tab: 4 files, with the lines added and removed for each, one marked new and one marked written, and the Review button.](images/column-changes.jpg)

Click a file to unfold its changes. The **Open the file** button on its row opens the file itself. For a file changed by an agent, Pier does not have the change: a click opens the file. **Review** opens all the changes in a page.

| Mark | Meaning |
| --- | --- |
| `+24 −6` | Lines added and removed |
| **new** | Pi created the file |
| **written** | Pi wrote the file, and Pier does not have the details of the change: a very long file, or a conversation from before Pier kept them |
| **by** and a name | An [agent](models-and-agents.md) changed it. If Pi changed it too, the lines are Pi's. |

What is not listed:

- **Files changed by a command**, but for [documents](#what-changed-in-a-document). If Pi runs `npm install` or a script that rewrites files, this tab does not know. In a git repository, the [Git tab](git.md#see-what-is-not-committed) shows them all.
- Your own edits. Until you save them, they are in the file's **Changes** view. Once saved, the Git tab shows the file.
- What an agent did in its own copy of the project, until you merge it. See [Models and agents](models-and-agents.md).

A file outside the project is listed, but Pier does not open it.

To undo changes, see [Restore points](restore-points.md). Pier has no button to undo a single file or a single line.

### What changed in a document

When Pi's work ends, Pier compares the Word, Excel, PowerPoint and PDF files of the project with what they were before your message. Those that changed are in the list, with the words before and after, whatever Pi changed them with: `make_document`, or a script.

- In Word, PowerPoint and PDF files, each sentence is a line.
- In Excel files, each row is a line, with its cells separated by commas. The formulas come after, 30 at most for each sheet.
- **Changed, but not in the words Pier reads** means that something else did: colours, sizes, pictures, the top and the foot of Word's pages, a hidden sheet.

This needs [restore points](restore-points.md): a document they do not hold, for example one git ignores, is not compared. A document that you or another program change while Pi works is listed too. Pier compares 30 documents at most for each of your messages, of 30 MB at most each.

## Review the changes

To see every change of the conversation in one page, use one of these:

- **Review** in the **Changes** tab;
- the chip above the message box that names the files changed. It shows when the right column is hidden;
- Ctrl+K, then **See the changes**.

For the changes of one answer only, click **Show changes** under it: they unfold in the conversation.

![The review page: the arrow back, 1 file with 1 line added, the hint "Click a line to leave Pi a note", and the change with its line numbers.](images/review-page.jpg)

Click a file's name to fold it. With several files, **Fold all** and **Unfold all** work on the whole page. Put the pointer on a file's row to get its **Open the file** button. The arrow at the top left (**Back to the conversation**), Escape or Ctrl+W go back.

For a file written by an agent, the page shows the first 40 lines of the file as it is now, because Pier does not have the change itself. Open the file to see the rest. If it was deleted since, the page says "It is not in the folder any more."

## Leave Pi a note on a line

1. On the review page, click a line.
2. Write your note in the field that opens ("A note for Pi on this line").
3. Press Enter or click **Add to my message**. **Cancel** or Escape closes the field.

The note goes into the message box with the file, the line number and the text of the line, for example ``src/a.rs:42 `let x = 1;`: rename this``. On a removed line, it says "removed line" in place of the number. If you click another line before adding the note, the note moves there. You can add several notes on several files. Nothing is sent until you send the message.

## How to read a change

- A line that starts with `+`, in green, was added.
- A line that starts with `-`, in red, was removed. A modified line shows as one removed and one added.
- In a modified line, the words that differ have a stronger colour.
- Lines without colour did not change. Three of them are shown around each change.
- A line that starts with `@@` gives the position: `@@ -10,3 +10,4 @@` means that 3 lines from line 10 became 4 lines from line 10.

Pier keeps the first 3,000 lines of a change and says how many it left out. A line over 10,000 characters is cut, with the number of characters left out.

In an open file, **Changes** shows the edits in order: first your own edits that are not saved, then each of Pi's edits ("Pi's edit 1 of 3"). If your version differs from the saved one by more than 3,000 lines, both are shown whole.
