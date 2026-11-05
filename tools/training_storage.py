"""One restart inventory, then event-driven logical-byte accounting."""
import os
import stat
from pathlib import Path
from training_retention import safe_path


class StorageAccounting:
    def __init__(self, root):
        self.root=safe_path(root,root)
        self.sizes={}
        self.by_parent={}
        self.total_bytes=0
        self.note_tree(self.root)

    def note_file(self,path):
        path=safe_path(self.root,path,must_exist=False)
        try:info=path.stat()
        except FileNotFoundError:
            self.forget(path)
            return
        if not stat.S_ISREG(info.st_mode):return
        size=info.st_size
        self.total_bytes+=size-self.sizes.get(path,0)
        self.sizes[path]=size
        self.by_parent.setdefault(path.parent,set()).add(path)

    def note_tree(self,folder):
        folder=safe_path(self.root,folder,must_exist=False)
        if not folder.exists():return
        for base,dirs,names in os.walk(folder,followlinks=False):
            for name in dirs:safe_path(self.root,Path(base)/name)
            current={Path(base)/name for name in names}
            for previous in self.by_parent.get(Path(base),set())-current:self.forget(previous)
            for path in current:self.note_file(path)

    def forget(self,path):
        path=safe_path(self.root,path,must_exist=False)
        self.total_bytes-=self.sizes.pop(path,0)
        self.by_parent.get(path.parent,set()).discard(path)
