mod view;

use std::collections::HashSet;

use crate::workbench::catalog::{self, Catalog, Dialect};

pub struct TableRef {
    pub schema: Option<String>,
    pub table: String,
    pub cte: bool,
}

pub struct JoinRef {
    pub left: usize,
    pub right: usize,
    pub columns: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableKey {
    schema: String,
    table: String,
}

#[derive(Clone, Debug)]
struct ReadTable {
    key: TableKey,
    schema: Option<String>,
    table: String,
}

#[derive(Clone, Debug)]
struct Join {
    left: TableKey,
    right: TableKey,
    columns: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Reads {
    tables: Vec<ReadTable>,
    joins: Vec<Join>,
}

impl Reads {
    pub fn new(references: &[TableRef], joins: &[JoinRef]) -> Self {
        let read = |table: &TableRef| ReadTable {
            key: TableKey {
                schema: table.schema.as_deref().unwrap_or("main").to_lowercase(),
                table: table.table.to_lowercase(),
            },
            schema: table.schema.clone(),
            table: table.table.clone(),
        };
        let mut tables: Vec<ReadTable> = vec![];
        for table in references.iter().filter(|t| !t.cte) {
            let table = read(table);
            if !tables.iter().any(|t| t.key == table.key) {
                tables.push(table);
            }
        }
        let joins = joins
            .iter()
            .filter_map(|join| {
                let (left, right) = (references.get(join.left)?, references.get(join.right)?);
                (!left.cte && !right.cte).then(|| Join {
                    left: read(left).key,
                    right: read(right).key,
                    columns: join.columns.clone(),
                })
            })
            .collect();
        Self { tables, joins }
    }

    pub fn tables(&self) -> impl Iterator<Item = (TableKey, String, String)> + '_ {
        self.tables.iter().map(|table| {
            let node = node(table);
            (node.key, node.title, node.label)
        })
    }

    pub fn join_columns(&self) -> Vec<String> {
        let mut columns: Vec<String> = vec![];
        for (a, b) in self.joins.iter().flat_map(|join| &join.columns) {
            let shown = if a.eq_ignore_ascii_case(b) {
                a.clone()
            } else {
                format!("{a} = {b}")
            };
            if !columns.contains(&shown) {
                columns.push(shown);
            }
        }
        columns
    }

    pub(crate) fn reads(&self, key: &TableKey) -> bool {
        self.tables.iter().any(|t| &t.key == key)
    }

    fn joins(&self, a: &TableKey, b: &TableKey) -> bool {
        self.joins
            .iter()
            .any(|j| (&j.left, &j.right) == (a, b) || (&j.left, &j.right) == (b, a))
    }
}

pub(crate) struct Node {
    pub key: TableKey,
    pub title: String,
    pub folder: Option<String>,
    pub label: String,
}

pub(crate) struct Edge {
    pub a: usize,
    pub b: usize,
    pub columns: Vec<(String, String)>,
}

pub(crate) struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

pub(crate) struct Row {
    pub node: usize,
    pub guides: Vec<bool>,
    pub last: bool,
    pub via: Option<(usize, usize)>,
    pub also: Vec<(usize, usize)>,
}

impl Graph {
    pub(crate) fn of<'a>(reads: impl IntoIterator<Item = &'a Reads>) -> Option<Self> {
        let mut graph = Self {
            nodes: vec![],
            edges: vec![],
        };
        let reads: Vec<&Reads> = reads.into_iter().collect();
        for table in reads.iter().flat_map(|r| &r.tables) {
            if graph.node(&table.key).is_none() {
                graph.nodes.push(node(table));
            }
        }
        for join in reads.iter().flat_map(|r| &r.joins) {
            let (Some(l), Some(r)) = (graph.node(&join.left), graph.node(&join.right)) else {
                continue;
            };
            if l == r {
                continue;
            }
            let at = match graph
                .edges
                .iter()
                .position(|e| (e.a, e.b) == (l, r) || (e.a, e.b) == (r, l))
            {
                Some(at) => at,
                None => {
                    graph.edges.push(Edge {
                        a: l,
                        b: r,
                        columns: vec![],
                    });
                    graph.edges.len() - 1
                }
            };
            let edge = &mut graph.edges[at];
            for (left, right) in &join.columns {
                let pair = if edge.a == l {
                    (left.clone(), right.clone())
                } else {
                    (right.clone(), left.clone())
                };
                if !edge.columns.contains(&pair) {
                    edge.columns.push(pair);
                }
            }
        }
        (!graph.nodes.is_empty()).then_some(graph)
    }

    fn node(&self, key: &TableKey) -> Option<usize> {
        self.nodes.iter().position(|n| &n.key == key)
    }

    pub(crate) fn trees(&self) -> Vec<Vec<Row>> {
        let neighbours = |n: usize| {
            self.edges.iter().enumerate().filter_map(move |(ix, e)| {
                if e.a == n {
                    Some((ix, e.b))
                } else if e.b == n {
                    Some((ix, e.a))
                } else {
                    None
                }
            })
        };
        let mut parent: Vec<Option<(usize, usize)>> = vec![None; self.nodes.len()];
        let mut children: Vec<Vec<usize>> = vec![vec![]; self.nodes.len()];
        let mut seen = vec![false; self.nodes.len()];
        let mut tree_edges = HashSet::new();
        let mut roots = vec![];
        for root in 0..self.nodes.len() {
            if seen[root] {
                continue;
            }
            seen[root] = true;
            roots.push(root);
            let mut queue = std::collections::VecDeque::from([root]);
            while let Some(at) = queue.pop_front() {
                for (edge, next) in neighbours(at) {
                    if !seen[next] {
                        seen[next] = true;
                        parent[next] = Some((edge, at));
                        children[at].push(next);
                        tree_edges.insert(edge);
                        queue.push_back(next);
                    }
                }
            }
        }
        let mut trees = vec![];
        let mut placed = vec![false; self.nodes.len()];
        for root in roots {
            let mut rows = vec![];
            let mut stack = vec![(root, vec![], true)];
            while let Some((at, guides, last)) = stack.pop() {
                placed[at] = true;
                let also = neighbours(at)
                    .filter(|(edge, other)| !tree_edges.contains(edge) && placed[*other])
                    .collect();
                let mut inner: Vec<bool> = guides.clone();
                if parent[at].is_some() {
                    inner.push(!last);
                }
                let count = children[at].len();
                for (ix, &child) in children[at].iter().enumerate().rev() {
                    stack.push((child, inner.clone(), ix + 1 == count));
                }
                rows.push(Row {
                    node: at,
                    guides,
                    last,
                    via: parent[at],
                    also,
                });
            }
            trees.push(rows);
        }
        trees
    }

    pub(crate) fn label(&self, edge: usize, from: usize) -> Vec<[String; 4]> {
        let edge = &self.edges[edge];
        let (near, far) = if edge.a == from {
            (edge.a, edge.b)
        } else {
            (edge.b, edge.a)
        };
        edge.columns
            .iter()
            .map(|(a, b)| {
                let (near_column, far_column) = if edge.a == from { (a, b) } else { (b, a) };
                [
                    self.nodes[near].label.clone(),
                    near_column.clone(),
                    self.nodes[far].label.clone(),
                    far_column.clone(),
                ]
            })
            .collect()
    }

    pub(crate) fn joined_by(&self, reads: &Reads, edge: usize) -> bool {
        let edge = &self.edges[edge];
        reads.joins(&self.nodes[edge.a].key, &self.nodes[edge.b].key)
    }
}

fn node(table: &ReadTable) -> Node {
    match table.table.rsplit_once('/') {
        Some((folder, name)) if table.schema.is_none() => Node {
            key: table.key.clone(),
            title: name.to_owned(),
            folder: Some(format!("{folder}/")),
            label: name.to_owned(),
        },
        _ => {
            let schema = table.schema.as_deref().unwrap_or("main");
            Node {
                key: table.key.clone(),
                title: catalog::qualified("main", &table.table),
                folder: (schema != "main").then(|| catalog::qualified("main", schema)),
                label: catalog::qualified(schema, &table.table),
            }
        }
    }
}

pub(crate) fn size(catalog: &Catalog, key: &TableKey) -> Option<String> {
    if catalog.dialect != Dialect::DuckDb {
        return None;
    }
    let info = catalog
        .tables
        .get(&(key.schema.clone(), key.table.clone()))
        .or_else(|| {
            catalog.tables.iter().find_map(|((schema, table), info)| {
                (schema.eq_ignore_ascii_case(&key.schema) && table.eq_ignore_ascii_case(&key.table))
                    .then_some(info)
            })
        })?;
    Some(match info.rows {
        Some(1) => "1 row".to_owned(),
        Some(n) => format!("{} rows", catalog::approx(n)),
        None => "view".to_owned(),
    })
}
