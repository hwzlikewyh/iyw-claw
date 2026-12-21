use super::*;
use gpui_kit::component::ActiveTheme;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    expanded: HashSet<usize>,
    visible: Vec<usize>,
    files:usize,
}
struct Node {
    path:String,
    parent:Option<usize>,
    bytes:Option<String>,
}
impl Tree {
    pub(super) fn new(rows:&Value)->Self {
        let mut groups=BTreeMap::<&str,Vec<(&str,&Value)>>::new();
        let mut files=Vec::new();
        for row in rows.as_array().into_iter().flatten(){
            let Some(path)=row["path"].as_str() else {continue};
            if let Some((dir,_))=path.split_once('/') {
                groups.entry(dir).or_default().push((path,&row["size"]));
            }else{files.push((path,&row["size"]));}
        }
        let mut tree=Self::default();
        for (dir,items) in groups {
            let index=tree.nodes.len();
            tree.nodes.push(Node{path:dir.into(),parent:None,bytes:None});
            for (path,size) in items {tree.add_file((path,size),Some(index));}
        }
        files.sort_unstable_by_key(|(path,_)|*path);
        for file in files {tree.add_file(file,None);}
        tree.refresh();
        tree
    }
    fn add_file(&mut self,(path,size):(&str,&Value),parent:Option<usize>){
        self.nodes.push(Node{path:path.into(),parent,bytes:Some(view::size(size))});
        self.files+=1;
    }
    fn refresh(&mut self){
        self.visible.clear();
        self.visible.extend(self.nodes.iter().enumerate().filter_map(|(i,node)|
            node.parent.is_none_or(|p|self.expanded.contains(&p)).then_some(i)));
    }
    pub(super) fn view(&self,cx:&Context<Detail>)->Div{
        if self.nodes.is_empty(){return div().p_3().text_xs().child("暂无文件")}
        let mut header=h_flex().gap_1().child(div().flex_1().text_xs().child(format!("共 {} 个文件",self.files)));
        for (i,label) in ["全部展开","全部收起"].into_iter().enumerate(){
            header=header.child(Button::new(("toggle-market-files",i)).xsmall().ghost().rounded_full().label(label)
                .on_click(cx.listener(move|s,_,_,cx|{
                    let tree=&mut s.tree;
                    tree.expanded.clear();
                    if i==0 {tree.expanded.extend(tree.nodes.iter().enumerate().filter_map(|(n,node)|node.bytes.is_none().then_some(n)));}
                    tree.refresh();
                    cx.notify();
                })));
        }
        let owner=cx.weak_entity();
        let count=self.visible.len();
        let list=uniform_list("market-file-tree",count,move|range,_,cx|{
            let Some(view)=owner.upgrade() else{return vec![]};
            let tree=&view.read(cx).tree;
            range.filter_map(|i|tree.visible.get(i).map(|&ix|tree.row(ix,owner.clone(),cx))).collect::<Vec<_>>()
        });
        v_flex().gap_1().child(header).child(div().h(rems(18.)).rounded(px(8.)).border_1()
            .border_color(Colors::get(cx).border).overflow_hidden().child(list.size_full()))
    }
    fn row(&self,i:usize,owner:WeakEntity<Detail>,cx:&App)->AnyElement{
        let node=&self.nodes[i];
        let path=node.path.clone();
        let name=path.rsplit('/').next().unwrap_or("").to_owned();
        let row=h_flex().h_6().pl(px(if node.parent.is_some(){24.}else{8.})).pr_2().gap_1p5().text_xs();
        let colors=Colors::get(cx);
        if let Some(size)=&node.bytes {
            return row.id(("market-file",i)).tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(path.clone()).build(w,cx))
                .child(div().size_4()).child(Icon::from(IconName::File).size(px(14.)).text_color(colors.muted_fg))
                .child(div().min_w_0().flex_1().truncate().font_family(cx.theme().mono_font_family.clone()).child(name))
                .child(div().text_size(px(10.)).text_color(colors.muted_fg).child(size.clone())).into_any_element()
        }
        let open=self.expanded.contains(&i);
        row.child(gpui_kit::base::Button::new(("market-directory",i)).flex().gap_1p5().items_center()
            .accessibility_label(format!("{} {name}",if open{"收起"}else{"展开"})).aria_expanded(open)
            .rounded(px(6.)).hover(move|v|v.bg(colors.muted)).focus_visible(move|v|v.bg(colors.muted))
            .child(Icon::from(if open{IconName::ChevronDown}else{IconName::ChevronRight}).size_4())
            .child(Icon::from(if open{IconName::FolderOpen}else{IconName::Folder}).size(px(14.)).text_color(rgb(0xf59e0b)))
            .child(div().truncate().child(name))
            .on_click(move|_,_,cx|{
                let _=owner.update(cx,|s,cx|{
                    if !s.tree.expanded.remove(&i){s.tree.expanded.insert(i);}
                    s.tree.refresh();cx.notify();
                });
            })).into_any_element()
    }
}
