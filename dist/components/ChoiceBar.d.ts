import type { Blocked } from '../types';
/** Keys that pick (or, in a multi select, toggle) `key`. A direct menu takes the digit. Else, from the highlighted
 * option, up/down then enter (space to toggle); without a known highlight, the digit itself. */
export declare function choiceKeys(b: Blocked, key: string): string[];
export interface ChoiceBarProps {
    blocked: Blocked;
    onKeys: (keys: string[]) => Promise<unknown> | void;
    /** Types text into the pane, for a write-in. Without it the write-in is a plain option. Rejects when not sent. */
    onText?: (text: string) => Promise<unknown>;
}
/** The agent's choice menu as buttons under the last message. */
export declare function ChoiceBar({ blocked, onKeys, onText }: ChoiceBarProps): import("react").JSX.Element | null;
