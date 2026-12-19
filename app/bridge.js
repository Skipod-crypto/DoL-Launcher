// This script is served only on the version's origin. No management API here.
'use strict';
const manager = '__MANAGER_ORIGIN__';
const stores = ['saves', 'details'];
function openDB() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('idb', 1);
    req.onupgradeneeded = () => {
      for (const name of stores) req.result.createObjectStore(name, {keyPath:'slot'});
    };
    req.onerror = () => reject(req.error);
    req.onsuccess = () => resolve(req.result);
  });
}

// Refuse non-JSON values rather than silently losing Date, Map, etc. on export.
function checkJSON(value) {
  if (value === null || ['string','boolean'].includes(typeof value)) return;
  if (typeof value === 'number' && Number.isFinite(value)) return;
  if (typeof value !== 'object' || (!Array.isArray(value) && Object.getPrototypeOf(value) !== Object.prototype))
    throw new Error('发现非 JSON 存档数据，请改用游戏内导出');
  for (const child of Object.values(value)) checkJSON(child);
}
async function transact(write, snapshot) {
  const db = await openDB();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(stores, write ? 'readwrite' : 'readonly');
      const requests = {};
      tx.onabort = () => reject(tx.error || new Error('存档事务取消'));
      tx.oncomplete = () => {
        if (write) return resolve({count:snapshot.saves.length});
        const result = {format:1, saves:requests.saves.result, details:requests.details.result};
        try { checkJSON(result); resolve(result); } catch (err) { reject(err); }
      };
      try {
        for (const name of stores) {
          const store = tx.objectStore(name);
          if (store.keyPath !== 'slot') throw new Error('存档数据库结构不匹配');
          if (!write) { requests[name] = store.getAll(); continue; }
          if (snapshot.format !== 1 || !Array.isArray(snapshot[name])) throw new Error('无效快照');
          store.clear();
          for (const row of snapshot[name]) store.add(row);
        }
      } catch (err) { tx.abort(); reject(err); }
    });
  } finally { db.close(); }
}
window.addEventListener('message', async e => {
  if (e.origin !== manager || e.source !== parent || !['read','write'].includes(e.data?.op)) return;
  try {
    const data = await transact(e.data.op === 'write', e.data.snapshot);
    parent.postMessage({ok:true,data}, manager);
  } catch (err) { parent.postMessage({ok:false,error:err.message}, manager); }
});
