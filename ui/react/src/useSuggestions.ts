// The React binding of the sharing dialog's field and its suggestions, as
// artboard 02 of the sharing dialog mockup (Q3N6NoyCtCJSARfDHHVPJq, version
// 1795512509-2db6) draws them: a combobox whose listbox holds the people
// the owner shared with before, the teams the owner belongs to and the
// typed text. Arrow keys move through the options, Enter picks, and Escape
// closes the list before it reaches the dialog. Forget removes a person
// from the owner's suggestions and changes no grant.
import {
  firstShareHint,
  forgetFailedText,
  forgetText,
  peopleGroup,
  recipientMeta,
  suggestionsLabel,
  teamMeta,
  teamsGroup,
  typedMeta,
  typedOption,
} from "@flare/headless/sharing/a11y";
import { type IdentityKind, type Pick, pickOf } from "@flare/headless/sharing/picks";
import {
  type Forget,
  type LoadSuggestions,
  type SuggestionSource,
  suggest,
} from "@flare/headless/sharing/suggestions";
import {
  type ChangeEvent,
  type KeyboardEvent,
  type MouseEvent,
  type RefObject,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";

export interface OptionView {
  readonly key: string;
  readonly kind: "person" | "team" | "typed";
  readonly name: string;
  readonly meta: string;
  readonly active: boolean;
  readonly optionProps: {
    readonly id: string;
    readonly role: "option";
    readonly "aria-selected": boolean;
    readonly onMouseDown: (event: MouseEvent) => void;
    readonly onClick: () => void;
  };
  readonly forgetProps?: {
    readonly type: "button";
    readonly tabIndex: -1;
    readonly "aria-label": string;
    readonly children: string;
    readonly onMouseDown: (event: MouseEvent) => void;
    readonly onClick: (event: MouseEvent) => void;
  };
}

export interface SuggestionGroup {
  /** The group's heading; the typed option's group has none. */
  readonly label?: string;
  readonly options: readonly OptionView[];
}

export interface SuggestionsView {
  readonly inputProps: {
    readonly id: string;
    readonly ref: RefObject<HTMLInputElement | null>;
    readonly type: "text";
    readonly role: "combobox";
    readonly autoComplete: "off";
    readonly "aria-autocomplete": "list";
    readonly "aria-expanded": boolean;
    readonly "aria-controls"?: string;
    readonly "aria-activedescendant"?: string;
    readonly value: string;
    readonly onChange: (event: ChangeEvent<HTMLInputElement>) => void;
    readonly onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => void;
  };
  /** Present while the list is open. */
  readonly listbox?: {
    readonly listboxProps: {
      readonly id: string;
      readonly role: "listbox";
      readonly "aria-label": string;
    };
    readonly groups: readonly SuggestionGroup[];
    /** The typed text, which a front end may mark inside each name. */
    readonly query: string;
  };
  /** The hint for an owner with no past recipients, shown while the list is closed. */
  readonly hint?: string;
  /** How many members each of the caller's teams has, by name, once read. */
  readonly members: ReadonlyMap<string, number>;
}

export interface SuggestionsOptions {
  readonly identity: IdentityKind;
  readonly suggest: LoadSuggestions;
  readonly forget: Forget;
  /** The names already picked, as the grant request names them. */
  readonly picked: readonly string[];
  /** The grantees the flare already has. */
  readonly granted: readonly string[];
  readonly onPick: (pick: Pick) => void;
  readonly onAnnounce: (text: string) => void;
  readonly now: () => number;
}

interface Choice {
  readonly key: string;
  readonly kind: OptionView["kind"];
  readonly name: string;
  readonly meta: string;
  readonly pick: Pick;
  readonly forget?: string;
}

export function useSuggestions(options: SuggestionsOptions): SuggestionsView {
  const { identity, picked, granted, onPick, onAnnounce, now } = options;
  const id = useId();
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [found, setFound] = useState<{ query: string; source: SuggestionSource } | undefined>();
  const [none, setNone] = useState(false);
  const [forgotten, setForgotten] = useState<ReadonlySet<string>>(new Set());
  const load = useRef(options.suggest);
  const forget = useRef(options.forget);
  const asked = useRef(0);

  useEffect(() => {
    let current = true;
    void load.current("").then((source) => {
      if (!current || source === undefined) return;
      setNone(source.recipients.length === 0);
      setFound((last) => last ?? { query: "", source });
    });
    return () => {
      current = false;
    };
  }, []);

  const query = text.trim();
  const ask = (next: string) => {
    asked.current += 1;
    const mine = asked.current;
    void load.current(next.trim()).then((source) => {
      if (mine === asked.current && source !== undefined) setFound({ query: next.trim(), source });
    });
  };

  const source = found?.source ?? { recipients: [], teams: [] };
  const shown = suggest({
    query,
    recipients: source.recipients.filter((each) => !forgotten.has(each.person)),
    teams: source.teams,
    picked,
    granted,
  });
  const choices: Choice[] = [
    ...shown.people.map((each) => ({
      key: `person:${each.person}`,
      kind: "person" as const,
      name: each.person,
      meta: recipientMeta(each.shares, each.lastShared, now()),
      pick: { kind: "person" as const, person: each.person },
      forget: each.person,
    })),
    ...shown.teams.map((each) => ({
      key: `team:${each.name}`,
      kind: "team" as const,
      name: `team:${each.name}`,
      meta: teamMeta(each.members, each.role),
      pick: { kind: "team" as const, name: each.name },
    })),
    ...(shown.typed === undefined
      ? []
      : (() => {
          const pick = pickOf(shown.typed, identity);
          return pick === undefined
            ? []
            : [
                {
                  key: "typed",
                  kind: "typed" as const,
                  name: typedOption(shown.typed),
                  meta: typedMeta,
                  pick,
                },
              ];
        })()),
  ];
  const listed = open && query !== "" && choices.length > 0;
  const at = Math.min(active, Math.max(0, choices.length - 1));
  const optionId = (index: number) => `${id}-option-${index}`;
  const listboxId = `${id}-listbox`;

  const choose = (choice: Choice) => {
    onPick(choice.pick);
    setText("");
    setOpen(false);
    setActive(0);
    inputRef.current?.focus();
  };
  const keep = (event: MouseEvent) => event.preventDefault();

  const view = (choice: Choice, index: number): OptionView => ({
    key: choice.key,
    kind: choice.kind,
    name: choice.name,
    meta: choice.meta,
    active: index === at,
    optionProps: {
      id: optionId(index),
      role: "option",
      "aria-selected": index === at,
      onMouseDown: keep,
      onClick: () => choose(choice),
    },
    ...(choice.forget === undefined
      ? {}
      : {
          forgetProps: {
            type: "button" as const,
            tabIndex: -1 as const,
            "aria-label": `${forgetText} ${choice.forget}`,
            children: forgetText,
            onMouseDown: keep,
            onClick: (event: MouseEvent) => {
              event.stopPropagation();
              const person = choice.forget ?? "";
              void forget.current(person).then((ok) => {
                if (ok) setForgotten((last) => new Set([...last, person]));
                else onAnnounce(forgetFailedText);
              });
            },
          },
        }),
  });

  const views = choices.map(view);
  const groups: SuggestionGroup[] = [
    { label: peopleGroup, options: views.filter((each) => each.kind === "person") },
    { label: teamsGroup, options: views.filter((each) => each.kind === "team") },
    { options: views.filter((each) => each.kind === "typed") },
  ].filter((group) => group.options.length > 0);

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp": {
        event.preventDefault();
        if (!listed) {
          setOpen(true);
          return;
        }
        const step = event.key === "ArrowDown" ? 1 : choices.length - 1;
        setActive((at + step) % choices.length);
        return;
      }
      case "Enter": {
        event.preventDefault();
        const choice = listed ? choices[at] : undefined;
        if (choice) {
          choose(choice);
          return;
        }
        const pick = pickOf(text, identity);
        if (pick) choose({ key: "typed", kind: "typed", name: text, meta: "", pick });
        return;
      }
      case "Escape":
        if (listed) {
          event.stopPropagation();
          setOpen(false);
        }
        return;
      default:
        return;
    }
  };

  return {
    inputProps: {
      id: `${id}-field`,
      ref: inputRef,
      type: "text",
      role: "combobox",
      autoComplete: "off",
      "aria-autocomplete": "list",
      "aria-expanded": listed,
      ...(listed ? { "aria-controls": listboxId, "aria-activedescendant": optionId(at) } : {}),
      value: text,
      onChange: (event) => {
        setText(event.target.value);
        setOpen(true);
        setActive(0);
        ask(event.target.value);
      },
      onKeyDown,
    },
    ...(listed
      ? {
          listbox: {
            listboxProps: { id: listboxId, role: "listbox", "aria-label": suggestionsLabel },
            groups,
            query,
          },
        }
      : {}),
    ...(none && !listed ? { hint: firstShareHint(identity) } : {}),
    members: new Map(source.teams.map((team) => [team.name, team.members])),
  };
}
