/** A counted string: one form per `Intl.PluralRules` category; a category without a form uses `other`. */
export type Plural = { one: string; other: string; zero?: string; two?: string; few?: string; many?: string };
export type Entry = string | Plural;

/** The shape the English catalogue must have, from the French one: same keys, same kind of entry, no extra key. */
export type Translation<T> = [keyof T] extends [never]
  ? Record<string, never>
  : { [K in keyof T]: T[K] extends string ? string : Plural };
