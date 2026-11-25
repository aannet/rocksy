// Synthetic note of about 320 KB for the right panel extractors: no real content.

export interface LargeNote {
  text: string;
  /** Expected outline: level and visible text. */
  headings: [number, string][];
}

export function largeNote(minLength = 320 * 1024): LargeNote {
  const headings: [number, string][] = [];
  const parts = ["---\ntitle: Synthetic note\ntags:\n  - alpha\n  - beta/gamma\naliases: [a, b]\n---\n"];
  let length = parts[0].length;
  for (let i = 0; length < minLength; i++) {
    const level = 1 + (i % 6);
    headings.push([level, `Section ${i} with alias and code`], [3, `Quoted ${i}`], [2, `Setext ${i}`]);
    const block = [
      `${"#".repeat(level)} Section ${i} with [[target ${i}|alias]] and \`code\``,
      "",
      `Paragraph ${i} with **bold**, *emphasis*, ==highlight==, #tag/sub${i % 50}, [a link](http://example.com/${i}) and more words to fill the line.`,
      "Second line of the same paragraph, plain text, nothing special in it at all.",
      ...Array.from({ length: 6 }, (_, k) => `Filler ${k} of section ${i}: ordinary prose of a long note, with a few more words.`),
      "",
      "- item one #alpha",
      "  - nested item with [[another note]]",
      `- [ ] task ${i}`,
      "",
      "```js",
      `// # not a heading ${i}`,
      "const x = 1;",
      "```",
      "",
      `> ### Quoted ${i}`,
      "> quoted text",
      "",
      "| a | b |",
      "|---|---|",
      `| ${i} | cell |`,
      "",
      `Setext ${i}`,
      "---",
      "",
    ].join("\n");
    parts.push(block);
    length += block.length + 1;
  }
  return { text: parts.join("\n"), headings };
}
