// Node reports a language of its own: every test file starts in French, whatever the machine (docs/specs/i18n.md).
import { setLangForTests } from "../src/i18n";

setLangForTests("fr");
