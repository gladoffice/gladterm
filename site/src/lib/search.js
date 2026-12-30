// The index and the search field write text in the same way, also with special spaces.
export const searchable = (text) => text.replace(/\s+/g, ' ').trim().toLowerCase();
