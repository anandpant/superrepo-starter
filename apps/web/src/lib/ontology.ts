export const isLocalOntology =
  process.env.NODE_ENV === 'development' &&
  process.env.NEXT_PUBLIC_USE_LOCAL_ONTOLOGY === 'true';
