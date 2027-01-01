/* Native gesture arbitration: taps never call the primary action until the
 * double tap and long press have both failed. The surrounding scroll view's
 * pan recognizer and the mini-player pan remain independent. */
@interface LunavoTrackButton : UIButton
@property(nonatomic,copy) void (^primaryAction)(LunavoTrackButton *);
@property(nonatomic,copy) void (^trackMenuAction)(LunavoTrackButton *);
- (void)installTrackGestures;
@end
@implementation LunavoTrackButton
- (void)installTrackGestures {
  UITapGestureRecognizer *one=[[UITapGestureRecognizer alloc] initWithTarget:self action:@selector(primaryTap:)];
  UITapGestureRecognizer *two=[[UITapGestureRecognizer alloc] initWithTarget:self action:@selector(menuTap:)];
  two.numberOfTapsRequired=2;
  UILongPressGestureRecognizer *hold=[[UILongPressGestureRecognizer alloc] initWithTarget:self action:@selector(menuHold:)];
  hold.minimumPressDuration=.45;
  [one requireGestureRecognizerToFail:two];[one requireGestureRecognizerToFail:hold];
  [self addGestureRecognizer:two];[self addGestureRecognizer:hold];[self addGestureRecognizer:one];
  self.isAccessibilityElement=1;self.accessibilityTraits|=UIAccessibilityTraitButton;
  self.accessibilityCustomActions=@[[[UIAccessibilityCustomAction alloc] initWithName:@"Меню трека" target:self selector:@selector(menuAccessible:)]];
}
- (void)primaryTap:(UITapGestureRecognizer *)gesture {if(self.primaryAction)self.primaryAction(self);}
- (void)menuTap:(UITapGestureRecognizer *)gesture {if(self.trackMenuAction)self.trackMenuAction(self);}
- (void)menuHold:(UILongPressGestureRecognizer *)gesture {
  if(gesture.state==UIGestureRecognizerStateBegan&&self.trackMenuAction)self.trackMenuAction(self);
}
- (BOOL)accessibilityActivate {if(!self.primaryAction)return 0;self.primaryAction(self);return 1;}
- (BOOL)menuAccessible:(UIAccessibilityCustomAction *)action {
  if(!self.trackMenuAction)return 0;self.trackMenuAction(self);return 1;
}
@end

/* One native sheet, including subpages, shares the cover and grouped actions.
 * System presentation owns dismiss gestures, accessibility focus and safe areas. */
static NSDictionary *menuRow(NSInteger action,NSInteger group,NSString *glyph,NSString *title,NSString *note,BOOL selected,BOOL more,id payload){
  return @{@"title":title?:@"",@"glyph":glyph?:@"music.note",@"note":note?:@"",
    @"selected":[NSNumber numberWithBool:selected],@"more":[NSNumber numberWithBool:more],
    @"group":[NSNumber numberWithInteger:group],@"action":[NSNumber numberWithInteger:action],@"payload":payload?:@""};
}
@interface LunavoTrackMenuController : UIViewController <UITextFieldDelegate> {
  CGSize menuSize;
  UIScrollView *menuCard;UIButton *menuBackdrop;
  UIScrollView *menuScroll;
  NSArray *pageRows;
  id managedPlaylist;
  double safeTop,safeBottom;
  BOOL actionTaken,busy;
  NSInteger menuPage,generation;
  NSString *pageError,*draftName;
}
@property(nonatomic,copy) NSString *songTitle,*songArtists,*emptyNote;
@property(nonatomic,strong) UIImage *songCover;
@property(nonatomic,copy) NSArray *menuRows;
@property(nonatomic) BOOL mayLike,liked,collectionMode;
@property(nonatomic,copy) void (^onAction)(NSInteger,id);
@property(nonatomic,copy) NSInteger (^onRepeat)(void);
@property(nonatomic,copy) void (^loadPlaylists)(void (^)(NSArray *,NSString *));
@property(nonatomic,copy) void (^loadArtists)(void (^)(NSArray *,NSString *));
@property(nonatomic,copy) void (^savePlaylist)(id,NSString *,void (^)(NSString *));
@property(nonatomic,copy) void (^deletePlaylist)(id,void (^)(NSString *));
- (void)showList:(NSInteger)page;
- (void)refreshPage;
@end
@implementation LunavoTrackMenuController
- (void)finishAction:(NSInteger)identifier payload:(id)payload {
  if(actionTaken)return;
  actionTaken=1;generation++;[self.view endEditing:1];
  void (^action)(NSInteger,id)=self.onAction;
  [self dismissViewControllerAnimated:!UIAccessibilityIsReduceMotionEnabled() completion:^{if(action&&identifier)action(identifier,payload);}];
}
- (void)newPlaylistForm { [self productForm:0]; }
- (BOOL)accessibilityPerformEscape { [self finishAction:0 payload:nil];return 1; }
- (void)choose:(UIButton *)sender { [self finishAction:sender.tag payload:nil]; }
- (void)refreshPage {
  [menuScroll removeFromSuperview];menuScroll=nil;[self.view setNeedsLayout];
}
- (void)showRoot { generation++;busy=0;menuPage=0;pageError=nil;pageRows=nil;draftName=nil;[self refreshPage]; }
- (void)showList:(NSInteger)page {
  menuPage=page;pageRows=nil;pageError=nil;busy=1;NSInteger n=++generation;[self refreshPage];
  __weak LunavoTrackMenuController *weak=self;
  void (^done)(NSArray *,NSString *)=^(NSArray *items,NSString *error){
    LunavoTrackMenuController *owner=weak;if(!owner||owner->actionTaken||owner->generation!=n)return;
    owner->busy=0;owner->pageError=error;owner->pageRows=items;[owner refreshPage];
  };
  if(page==MenuPlaylists&&self.loadPlaylists)self.loadPlaylists(done);
  else if((page==MenuArtist||page==MenuSimilarArtists||page==MenuDislikeArtist)&&self.loadArtists)self.loadArtists(done);
  else done(nil,@"Не удалось загрузить список");
}
- (void)submitPlaylist:(id)playlist title:(NSString *)title {
  if(busy||!self.savePlaylist)return;
  if(title){title=[title stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];if(!title.length)return;}
  busy=1;pageError=nil;[self.view endEditing:1];NSInteger n=++generation;[self refreshPage];
  __weak LunavoTrackMenuController *weak=self;
  self.savePlaylist(playlist,title,^(NSString *error){
    LunavoTrackMenuController *owner=weak;if(!owner||owner->actionTaken||owner->generation!=n)return;
    owner->busy=0;if(!error){owner->draftName=nil;if(owner.collectionMode)[owner showList:MenuPlaylists];else [owner finishAction:0 payload:nil];return;}
    owner->pageError=error;[owner refreshPage];
  });
}
- (void)deleteManagedPlaylist {
  if(busy||!self.collectionMode||menuPage!=MenuManagePlaylist||!managedPlaylist||!self.deletePlaylist)return;
  busy=1;pageError=nil;NSInteger n=++generation;[self refreshPage];
  __weak LunavoTrackMenuController *weak=self;
  self.deletePlaylist(managedPlaylist,^(NSString *error){
    LunavoTrackMenuController *owner=weak;if(!owner||owner->actionTaken||owner->generation!=n)return;
    owner->busy=0;if(!error){owner->managedPlaylist=nil;[owner showList:MenuPlaylists];return;}
    owner->pageError=error;[owner refreshPage];
  });
}
- (LunavoDialog *)playlistForm:(BOOL)remove {
  id list=managedPlaylist;NSInteger origin=generation;
  NSString *message=remove?F(@"«%@» (треков: %ld) будет удалён из аккаунта. Отменить удаление нельзя.",str(get(list,@"title")),(long)[get(list,@"trackCount") integerValue]):self.collectionMode?@"Создайте плейлист и добавляйте любимые треки.":F(@"Создадим плейлист и добавим «%@».",self.songTitle);
  LunavoDialog *d=makeDialog(remove?@"Удалить плейлист?":@"Новый плейлист",message,@[@"Отмена",remove?@"Удалить":@"Создать"],1,remove?1:-1,0,^(NSInteger i,NSString *value){
    self->menuCard.hidden=0;self.view.backgroundColor=visualColor(0,.44);
    if(i!=1||self->actionTaken||self->busy||self->generation!=origin)return;
    if(remove){if(list==self->managedPlaylist)[self deleteManagedPlaylist];}else{self->draftName=value;[self submitPlaylist:nil title:value];}
  });
  if(!remove){d.hint=@"Например, В дорогу";d.inputLabel=@"Название";d.preset=draftName;d.maxLength=100;d.counterSuffix=@" · Публичный плейлист";}
  return d;
}
- (void)productForm:(BOOL)remove {
  if(busy||self.presentedViewController)return;
  LunavoDialog *d=[self playlistForm:remove];menuCard.hidden=1;self.view.backgroundColor=visualColor(0,0);
  [self presentViewController:d animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (NSArray *)visibleRows {
  if(!menuPage)return self.menuRows;
  NSMutableArray *out=[NSMutableArray new];
  if(!(self.collectionMode&&menuPage==MenuPlaylists))[out addObject:menuRow(MenuBack,0,@"chevron.left",@"Назад",nil,0,0,nil)];
  if(menuPage==MenuPlaylists){

    for(NSUInteger i=0;i<pageRows.count;i++){id entry=pageRows[i];
      [out addObject:menuRow(MenuPlaylistItem,2,@"music.note.list",str(get(entry,@"title")),F(@"Треков: %@",str(get(entry,@"trackCount"))),0,self.collectionMode,entry)];}
    if(pageError)[out addObject:menuRow(MenuRetryPlaylists,3,@"arrow.clockwise",@"Повторить загрузку",nil,0,0,nil)];
  }else if(menuPage==MenuManagePlaylist){
    [out addObject:menuRow(MenuOpenPlaylist,1,@"music.note.list",@"Открыть плейлист",nil,0,0,managedPlaylist)];
    if([str(get(managedPlaylist,@"kind")) integerValue]!=3)
      [out addObject:menuRow(MenuConfirmDeletePlaylist,2,@"trash",@"Удалить плейлист",nil,0,1,nil)];

  }else if(menuPage==MenuArtist||menuPage==MenuSimilarArtists||menuPage==MenuDislikeArtist){
    for(NSUInteger i=0;i<pageRows.count;i++){id entry=pageRows[i];
      [out addObject:menuRow(menuPage==MenuArtist?MenuArtistItem:menuPage,1,@"person",str(get(entry,@"name")),nil,0,0,entry)];}
    if(pageError)[out addObject:menuRow(MenuRetryArtists,2,@"arrow.clockwise",@"Повторить загрузку",nil,0,0,nil)];
  }
  return out;
}
- (void)chooseRow:(UIButton *)sender {
  if(actionTaken||busy||sender.superview!=menuScroll)return;
  NSArray *rows=[self visibleRows];if(sender.tag<0||sender.tag>=(NSInteger)rows.count)return;
  id row=rows[sender.tag],payload=get(row,@"payload");NSInteger action=[get(row,@"action") integerValue];
  switch(action){
    case MenuBack:
      if(menuPage==MenuManagePlaylist)[self showList:MenuPlaylists];
      else [self showRoot];return;
    case MenuPlaylists:case MenuRetryPlaylists:[self showList:MenuPlaylists];return;
    case MenuNewPlaylist:[self productForm:0];return;
    case MenuPlaylistItem:
      if(self.collectionMode){managedPlaylist=payload;menuPage=MenuManagePlaylist;pageError=nil;[self refreshPage];}
      else [self submitPlaylist:payload title:nil];return;
    case MenuConfirmDeletePlaylist:[self productForm:1];return;
    case MenuDeletePlaylist:[self deleteManagedPlaylist];return;
    case MenuArtist:case MenuSimilarArtists:case MenuDislikeArtist:if([get(row,@"more") integerValue]){[self showList:action];return;}break;
    case MenuRetryArtists:[self showList:menuPage];return;
    case MenuRepeat:{NSInteger mode=self.onRepeat?self.onRepeat():-1;if(mode<0){[self finishAction:0 payload:nil];return;}
      NSMutableArray *updated=[self.menuRows mutableCopy];updated[sender.tag]=menuRow(MenuRepeat,[get(row,@"group") integerValue],mode==RepeatOne?@"repeat.1":@"repeat",@"Повторять",mode==RepeatOne?@"Один трек":mode==RepeatAll?@"Всю очередь":@"Выключено",mode!=RepeatOff,0,nil);
      self.menuRows=updated;[self refreshPage];return;}
  }
  [self finishAction:action payload:payload];
}
- (void)viewDidLayoutSubviews {
  [super viewDidLayoutSubviews];CGSize size=self.view.bounds.size;UIEdgeInsets inset=self.view.safeAreaInsets;
  if(size.width<100||size.height<100)return;
  if(menuScroll&&size.width==menuSize.width&&size.height==menuSize.height&&inset.top==safeTop&&inset.bottom==safeBottom)return;
  menuSize=size;safeTop=inset.top;safeBottom=inset.bottom;
  double safeW=size.width-inset.left-inset.right,safeH=size.height-inset.top-inset.bottom;
  BOOL browse=menuPage==MenuPlaylists;LunavoDialogLayout g=dialogLayout(safeW,safeH,0,browse?2:1,0);double w=g.inner;
  [menuBackdrop removeFromSuperview];menuBackdrop=[UIButton buttonWithType:0];menuBackdrop.frame=self.view.bounds;menuBackdrop.isAccessibilityElement=0;[menuBackdrop addTarget:self action:@selector(choose:) forControlEvents:TAP];[self.view addSubview:menuBackdrop];
  [menuCard removeFromSuperview];UIScrollView *card=menuCard=[UIScrollView new];styleLunavoDialog(card);[self.view addSubview:card];
  self.view.backgroundColor=visualColor(0,.44);
  UIScrollView *scroll=menuScroll=[UIScrollView new];[card addSubview:scroll];double pos=0;
  NSString *caption=menuPage==MenuArtist?@"Исполнители":menuPage==MenuSimilarArtists?@"Похожие исполнители":menuPage==MenuDislikeArtist?@"Выберите исполнителя":menuPage==MenuManagePlaylist?str(get(managedPlaylist,@"title")):menuPage==MenuPlaylists?(self.collectionMode?@"Мои плейлисты":@"Добавить в плейлист"):self.songTitle;
  UILabel *title=label(scroll,R(0,0,w,1),caption,24,LunavoInk);title.font=[[UIFontMetrics defaultMetrics] scaledFontForFont:[UIFont systemFontOfSize:24 weight:.6]];title.numberOfLines=0;double th=[title sizeThatFits:(CGSize){w,10000}].height;title.frame=R(0,0,w,th);pos=th+10;
  if(self.songArtists.length&&!menuPage){UILabel *sub=label(scroll,R(0,pos,w,1),self.songArtists,14,LunavoMutedInk);sub.numberOfLines=0;double sh=[sub sizeThatFits:(CGSize){w,10000}].height;sub.frame=R(0,pos,w,sh);pos+=sh+10;}
  if(self.mayLike&&!menuPage){UIButton *like=[UIButton buttonWithType:1];like.frame=R(0,pos,w,48);styleLunavoAction(like,0);like.tag=MenuLike;like.enabled=!busy;
    [like setTitle:self.liked?@"Убрать отметку «Нравится»":@"Мне нравится" forState:0];[like addTarget:self action:@selector(choose:) forControlEvents:TAP];[scroll addSubview:like];pos+=56;}
  NSArray *rows=[self visibleRows];
  for(NSUInteger i=0;i<rows.count;i++){
    id row=rows[i];int group=[get(row,@"group") integerValue];BOOL first=i==0||[get(rows[i-1],@"group") integerValue]!=group;
    BOOL last=i+1==rows.count||[get(rows[i+1],@"group") integerValue]!=group;
    if(first&&i)pos+=10;
    BOOL selected=[get(row,@"selected") integerValue],more=[get(row,@"more") integerValue];NSString *note=str(get(row,@"note"));
    BOOL destructive=[get(row,@"action") integerValue]==MenuConfirmDeletePlaylist;
    int panel=destructive?LunavoAlternateCard:selected?LunavoSecondaryPanel:LunavoRaisedPanel,ink=destructive?LunavoOnAlternateCard:selected?LunavoOnSecondaryPanel:LunavoInk;
    UIButton *b=[UIButton buttonWithType:1];b.frame=R(0,pos,w,56);rounded(b,4);b.backgroundColor=rgb(panel);
    b.layer.cornerRadius=16;b.layer.maskedCorners=(first?3:0)|(last?12:0);
    symbolView(b,R(16,16,24,24),get(row,@"glyph"),ink);
    double captionW=w-70-(more?24:0);
    UILabel *caption=label(b,R(56,note.length?6:0,captionW,note.length?24:56),get(row,@"title"),16,ink);
    caption.isAccessibilityElement=0;caption.adjustsFontSizeToFitWidth=1;caption.minimumScaleFactor=.82;
    if(note.length){UILabel *detail=label(b,R(56,30,captionW,20),note,13,selected?ink:LunavoMutedInk);detail.isAccessibilityElement=0;}
    if(more)symbolView(b,R(w-34,18,18,20),@"chevron.right",ink);
    b.tag=i;b.enabled=!busy;b.alpha=busy?.55:1;b.accessibilityLabel=note.length?F(@"%@ · %@",caption.text,note):caption.text;
    if(selected)b.accessibilityTraits|=UIAccessibilityTraitSelected;
    [b addTarget:self action:@selector(chooseRow:) forControlEvents:TAP];[scroll addSubview:b];pos+=58;
  }
  if(self.emptyNote.length){label(scroll,R(6,pos+4,w-12,54),self.emptyNote,14,LunavoMutedInk).numberOfLines=3;pos+=62;}
  if(busy||pageError.length){UILabel *status=label(scroll,R(6,pos+4,w-12,44),busy?@"Загрузка…":pageError,14,LunavoMutedInk);status.numberOfLines=2;pos+=54;}
  else if(menuPage==MenuPlaylists&&!pageRows.count){label(scroll,R(6,pos+4,w-12,36),@"Пока нет своих плейлистов",14,LunavoMutedInk);pos+=44;}
  g=dialogLayout(safeW,safeH,pos,browse?2:1,browse&&w<245);card.frame=R(inset.left+(safeW-g.width)/2,inset.top+(safeH-g.cardHeight)/2,g.width,g.cardHeight);
  card.scrollEnabled=g.wholeScroll;card.contentSize=(CGSize){g.width,g.contentHeight};scroll.scrollEnabled=!g.wholeScroll;
  scroll.frame=R(g.pad,g.pad,w,g.bodyH);scroll.contentSize=(CGSize){w,pos};
  UIButton *close=[UIButton buttonWithType:1];double cw=browse&&!g.stacked?(w-8)/2:w;close.frame=R(g.pad,g.footerY,cw,48);styleLunavoAction(close,0);[close setTitle:@"Закрыть" forState:0];cw=g.stacked?w:dialogActionWidth(close);close.frame=R(g.pad,g.footerY,cw,48);
  [close addTarget:self action:@selector(choose:) forControlEvents:TAP];[card addSubview:close];
  if(browse){UIButton *create=[UIButton buttonWithType:1];create.frame=g.stacked?R(g.pad,g.footerY+56,w,48):R(g.pad+cw+8,g.footerY,cw,48);styleLunavoAction(create,1);[create setTitle:@"+  Создать плейлист" forState:0];if(!g.stacked){double bw=dialogActionWidth(create);if(bw>w-cw-8)bw=w-cw-8;create.frame=R(g.pad+cw+8,g.footerY,bw,48);}create.enabled=!busy;[create addTarget:self action:@selector(newPlaylistForm) forControlEvents:TAP];[card addSubview:create];}
}
@end
