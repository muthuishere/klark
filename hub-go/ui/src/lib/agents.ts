import { buildHierarchy, groupRows, hasHierarchy, paneStatus, rowScore, statusRank, workspaceLabel, type MachineTree, type Row } from '@muthuishere/klark-hub-ui';

/** Every agent of every online machine, in the sidebar's order (folded groups included). */
export function allAgents(items: MachineTree[]): Row[] {
  const plain = items.filter((i) => !hasHierarchy(i.tree) && i.machine.online).flatMap(({ machine, tree }) =>
    (tree?.panes ?? []).map((pane) => ({ machineId: machine.id, machineName: machine.name, pane, session: workspaceLabel(tree, pane.workspace_id) })));
  return [...buildHierarchy(items.filter((i) => i.machine.online), '', false).flat, ...groupRows(plain, '', false).flatMap((g) => g.rows)];
}

const rank = (r: Row) => statusRank(paneStatus(r.pane));

/** The jump list: with no query, blocked then working then idle; with one, the matches, blocked first then best first. */
export function rankAgents(rows: Row[], query: string): Row[] {
  const words = query.split(/\s+/).filter(Boolean);
  if (!words.length) return [...rows].sort((a, b) => rank(b) - rank(a));
  const blocked = (r: Row) => (paneStatus(r.pane) === 'blocked' ? 1 : 0);
  return rows.map((r) => ({ r, s: rowScore(r, words) })).filter((x) => x.s > 0)
    .sort((a, b) => blocked(b.r) - blocked(a.r) || b.s - a.s).map((x) => x.r);
}

/** The blocked agent after the open one, wrapping round; undefined when no other needs you. */
export function nextBlocked(rows: Row[], current?: { machine: string; pane: string }): Row | undefined {
  const at = rows.findIndex((r) => r.machineId === current?.machine && r.pane.pane_id === current?.pane);
  return [...rows.slice(at + 1), ...rows.slice(0, Math.max(at, 0))].find((r) => paneStatus(r.pane) === 'blocked');
}
