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
  UIView *menuHeader;
  UIScrollView *menuScroll;
  UITextField *nameField;
  UIButton *createButton;
  NSArray *pageRows;
  id managedPlaylist;
  double safeTop,safeBottom;
  BOOL actionTaken,busy;
  NSInteger menuPage,generation;
  NSString *pageError,*draftName;
}
@property(nonatomic,copy) NSString *songTitle,*songArtists;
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
@end
@implementation LunavoTrackMenuController
- (void)finishAction:(NSInteger)identifier payload:(id)payload {
  if(actionTaken)return;
  actionTaken=1;generation++;[self.view endEditing:1];
  void (^action)(NSInteger,id)=self.onAction;
  [self dismissViewControllerAnimated:!UIAccessibilityIsReduceMotionEnabled() completion:^{if(action&&identifier)action(identifier,payload);}];
}
- (void)choose:(UIButton *)sender { [self finishAction:sender.tag payload:nil]; }
- (void)refreshPage {
  if(nameField)draftName=nameField.text;
  [menuScroll removeFromSuperview];menuScroll=nil;nameField=nil;createButton=nil;[self.view setNeedsLayout];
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
  else if(page==MenuArtist&&self.loadArtists)self.loadArtists(done);
  else done(nil,@"Не удалось загрузить список");
}
- (void)submitPlaylist:(id)playlist title:(NSString *)title {
  if(busy||!self.savePlaylist)return;
  if(title){title=[title stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];if(!title.length)return;}
  busy=1;pageError=nil;[self.view endEditing:1];NSInteger n=++generation;[self refreshPage];
  __weak LunavoTrackMenuController *weak=self;
  self.savePlaylist(playlist,title,^(NSString *error){
    LunavoTrackMenuController *owner=weak;if(!owner||owner->actionTaken||owner->generation!=n)return;
    owner->busy=0;if(!error){if(owner.collectionMode)[owner showList:MenuPlaylists];else [owner finishAction:0 payload:nil];return;}
    owner->pageError=error;[owner refreshPage];
  });
}
- (void)deleteManagedPlaylist {
  if(busy||!self.collectionMode||menuPage!=MenuConfirmDeletePlaylist||!managedPlaylist||!self.deletePlaylist)return;
  busy=1;pageError=nil;NSInteger n=++generation;[self refreshPage];
  __weak LunavoTrackMenuController *weak=self;
  self.deletePlaylist(managedPlaylist,^(NSString *error){
    LunavoTrackMenuController *owner=weak;if(!owner||owner->actionTaken||owner->generation!=n)return;
    owner->busy=0;if(!error){owner->managedPlaylist=nil;[owner showList:MenuPlaylists];return;}
    owner->pageError=error;[owner refreshPage];
  });
}
- (void)playlistNameEdited:(UITextField *)sender {
  if(sender!=nameField)return;
  BOOL valid=[sender.text stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]].length>0;
  createButton.enabled=valid&&!busy;createButton.alpha=createButton.enabled?1:.55;
}
- (void)createFromField { [self submitPlaylist:nil title:nameField.text?:draftName?:@""]; }
- (BOOL)textFieldShouldReturn:(UITextField *)field {if(field==nameField)[self createFromField];return 1;}
- (NSArray *)visibleRows {
  if(!menuPage)return self.menuRows;
  NSMutableArray *out=[NSMutableArray new];
  NSString *heading=menuPage==MenuArtist?@"Исполнители":menuPage==MenuNewPlaylist?@"Новый плейлист":menuPage==MenuManagePlaylist?str(get(managedPlaylist,@"title")):menuPage==MenuConfirmDeletePlaylist?@"Удаление плейлиста":self.collectionMode?@"Мои плейлисты":@"Добавить в плейлист";
  if(!(self.collectionMode&&menuPage==MenuPlaylists))[out addObject:menuRow(MenuBack,0,@"chevron.left",heading,nil,0,0,nil)];
  if(menuPage==MenuPlaylists){
    if(!busy)[out addObject:menuRow(MenuNewPlaylist,1,@"plus",@"Новый плейлист…",nil,0,1,nil)];
    for(NSUInteger i=0;i<pageRows.count;i++){id entry=pageRows[i];
      [out addObject:menuRow(MenuPlaylistItem,2,@"music.note.list",str(get(entry,@"title")),F(@"Треков: %@",str(get(entry,@"trackCount"))),0,self.collectionMode,entry)];}
    if(pageError)[out addObject:menuRow(MenuRetryPlaylists,3,@"arrow.clockwise",@"Повторить загрузку",nil,0,0,nil)];
  }else if(menuPage==MenuManagePlaylist){
    [out addObject:menuRow(MenuOpenPlaylist,1,@"music.note.list",@"Открыть плейлист",nil,0,0,managedPlaylist)];
    if([str(get(managedPlaylist,@"kind")) integerValue]!=3)
      [out addObject:menuRow(MenuConfirmDeletePlaylist,2,@"trash",@"Удалить плейлист",nil,0,1,nil)];
  }else if(menuPage==MenuConfirmDeletePlaylist){
    [out addObject:menuRow(MenuDeletePlaylist,1,@"trash",@"Удалить навсегда",F(@"«%@»",str(get(managedPlaylist,@"title"))),0,0,nil)];
  }else if(menuPage==MenuArtist){
    for(NSUInteger i=0;i<pageRows.count;i++){id entry=pageRows[i];
      [out addObject:menuRow(MenuArtistItem,1,@"person",str(get(entry,@"name")),nil,0,0,entry)];}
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
      if(menuPage==MenuNewPlaylist||menuPage==MenuManagePlaylist)[self showList:MenuPlaylists];
      else if(menuPage==MenuConfirmDeletePlaylist){menuPage=MenuManagePlaylist;pageError=nil;[self refreshPage];}
      else [self showRoot];return;
    case MenuPlaylists:case MenuRetryPlaylists:[self showList:MenuPlaylists];return;
    case MenuNewPlaylist:menuPage=MenuNewPlaylist;pageError=nil;draftName=nil;[self refreshPage];return;
    case MenuPlaylistItem:
      if(self.collectionMode){managedPlaylist=payload;menuPage=MenuManagePlaylist;pageError=nil;[self refreshPage];}
      else [self submitPlaylist:payload title:nil];return;
    case MenuConfirmDeletePlaylist:menuPage=MenuConfirmDeletePlaylist;pageError=nil;[self refreshPage];return;
    case MenuDeletePlaylist:[self deleteManagedPlaylist];return;
    case MenuArtist:if([get(row,@"more") integerValue]){[self showList:MenuArtist];return;}break;
    case MenuRetryArtists:[self showList:MenuArtist];return;
    case MenuRepeat:{NSInteger mode=self.onRepeat?self.onRepeat():-1;if(mode<0){[self finishAction:0 payload:nil];return;}
      NSMutableArray *updated=[self.menuRows mutableCopy];updated[sender.tag]=menuRow(MenuRepeat,[get(row,@"group") integerValue],mode==RepeatOne?@"repeat.1":@"repeat",@"Повторять",mode==RepeatOne?@"Один трек":mode==RepeatAll?@"Всю очередь":@"Выключено",mode!=RepeatOff,0,nil);
      self.menuRows=updated;[self refreshPage];return;}
  }
  [self finishAction:action payload:payload];
}
- (void)viewDidLayoutSubviews {
  [super viewDidLayoutSubviews];CGSize size=self.view.bounds.size;UIEdgeInsets inset=self.view.safeAreaInsets;
  if(size.width<100||size.height<100)return;
  BOOL rebuild=!menuScroll||size.width!=menuSize.width;
  if(!rebuild&&size.height==menuSize.height&&inset.top==safeTop&&inset.bottom==safeBottom)return;
  menuSize=size;safeTop=inset.top;safeBottom=inset.bottom;
  double w=size.width-32,y=inset.top+18,available=size.height-y-76-inset.bottom-10;
  if(!rebuild){menuHeader.frame=R(16,y,w,64);menuScroll.frame=R(16,y+76,w,available>0?available:0);return;}
  if(nameField)draftName=nameField.text;
  self.view.backgroundColor=rgb(LunavoMutedPanel);
  [menuHeader removeFromSuperview];[menuScroll removeFromSuperview];nameField=nil;createButton=nil;
  UIView *header=menuHeader=[UIView new];header.frame=R(16,y,w,64);[self.view addSubview:header];
  art(header,R(0,4,56,56),self.songCover,16).isAccessibilityElement=0;
  double textW=w-70-(self.mayLike?52:0)-48;
  UILabel *title=label(header,R(70,3,textW,30),self.songTitle,19,LunavoInk);title.font=[UIFont systemFontOfSize:19 weight:.55];
  title.adjustsFontSizeToFitWidth=1;title.minimumScaleFactor=.82;
  label(header,R(70,33,textW,24),self.songArtists,14,LunavoMutedInk);
  if(self.mayLike){
    UIButton *like=[UIButton buttonWithType:1];like.frame=R(w-96,10,44,44);
    like.backgroundColor=rgb(self.liked?LunavoAccentCard:LunavoPanel);rounded(like,22);
    like.tintColor=rgb(self.liked?LunavoOnAccentCard:LunavoAccent);
    [like setImage:controlImage(self.liked?@"heart.fill":@"heart",44) forState:0];
    like.tag=MenuLike;like.enabled=!busy;like.accessibilityLabel=self.liked?@"Убрать отметку «Нравится»":@"Мне нравится";
    if(self.liked)like.accessibilityTraits|=UIAccessibilityTraitSelected;
    [like addTarget:self action:@selector(choose:) forControlEvents:TAP];[header addSubview:like];
  }
  UIButton *close=[UIButton buttonWithType:1];close.frame=R(w-44,10,44,44);close.backgroundColor=rgb(LunavoPanel);rounded(close,22);
  close.tintColor=rgb(LunavoInk);[close setImage:controlImage(@"xmark",36) forState:0];
  close.accessibilityLabel=@"Закрыть меню трека";[close addTarget:self action:@selector(choose:) forControlEvents:TAP];[header addSubview:close];
  y+=76;UIScrollView *scroll=menuScroll=[UIScrollView new];scroll.frame=R(16,y,w,available>0?available:0);[self.view addSubview:scroll];
  double pos=0;NSArray *rows=[self visibleRows];
  for(NSUInteger i=0;i<rows.count;i++){
    id row=rows[i];int group=[get(row,@"group") integerValue];BOOL first=i==0||[get(rows[i-1],@"group") integerValue]!=group;
    BOOL last=i+1==rows.count||[get(rows[i+1],@"group") integerValue]!=group;
    if(first&&i)pos+=10;
    BOOL selected=[get(row,@"selected") integerValue],more=[get(row,@"more") integerValue];NSString *note=str(get(row,@"note"));
    BOOL destructive=[get(row,@"action") integerValue]==MenuDeletePlaylist;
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
  if(menuPage==MenuNewPlaylist){
    UITextField *input=nameField=[UITextField new];input.frame=R(0,pos+8,w,52);input.backgroundColor=rgb(LunavoPanel);
    rounded(input,16);input.text=draftName;input.textColor=rgb(LunavoInk);input.placeholder=@"Название";input.accessibilityLabel=@"Название плейлиста";input.delegate=self;input.returnKeyType=9;
    UIView *padding=[UIView new];padding.frame=R(0,0,14,1);input.leftView=padding;input.leftViewMode=3;input.enabled=!busy;[scroll addSubview:input];
    UIButton *create=createButton=[UIButton buttonWithType:1];create.frame=R(0,pos+70,w,54);rounded(create,27);create.backgroundColor=rgb(LunavoAccent);[create setTitle:@"Создать и добавить трек" forState:0];[create setTitleColor:rgb(LunavoOnAccent) forState:0];create.enabled=!busy;
    [input addTarget:self action:@selector(playlistNameEdited:) forControlEvents:1<<17];
    [create addTarget:self action:@selector(createFromField) forControlEvents:TAP];[scroll addSubview:create];[self playlistNameEdited:input];pos+=132;
  }
  if(menuPage==MenuConfirmDeletePlaylist&&!pageError.length&&!busy){UILabel *note=label(scroll,R(6,pos+4,w-12,54),@"Плейлист будет удалён из аккаунта. Это действие нельзя отменить.",14,LunavoMutedInk);note.numberOfLines=2;pos+=62;}
  if(busy||pageError.length){UILabel *status=label(scroll,R(6,pos+4,w-12,44),busy?@"Загрузка…":pageError,14,LunavoMutedInk);status.numberOfLines=2;pos+=54;}
  else if(menuPage==MenuPlaylists&&!pageRows.count){label(scroll,R(6,pos+4,w-12,36),@"Пока нет своих плейлистов",14,LunavoMutedInk);pos+=44;}
  scroll.contentSize=(CGSize){w,pos+6};
}
@end
