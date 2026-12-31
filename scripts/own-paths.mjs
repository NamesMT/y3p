import path from 'node:path'

/**
 * Whether a file has the path of this folder in it, and so tells on which computer it was built. A folder like `/src`
 * is also a part of paths inside of crates, such as `core-1.0/src/lib.rs`: there it counts only at the start of a path.
 */
export function hasPath(bytes, folder) {
  const { root } = path.parse(folder)
  if (folder === root)
    return false
  const inside = `${folder}${path.sep}`
  return folder.slice(root.length).includes(path.sep)
    ? bytes.includes(inside)
    : new RegExp(`(?<![\\w.+-])${RegExp.escape(inside)}`).test(bytes.toString('latin1'))
}
