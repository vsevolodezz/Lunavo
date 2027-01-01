#import "DialogLayout.h"
/* Product dialogs use Lunavo colors and layout; only OS-owned pickers remain native. */
#ifndef WITH_APPLE_SDK
enum { UIModalPresentationOverFullScreen=5,UIModalTransitionStyleCrossDissolve=2 };
@interface UIViewController (LunavoPresentation)
@property(nonatomic) NSInteger modalTransitionStyle;
@end
@interface UILayoutGuide : NSObject
@property(readonly) CGRect layoutFrame;
@end
@interface UIView (LunavoKeyboard)
@property(readonly) UILayoutGuide *keyboardLayoutGuide;
@property BOOL accessibilityViewIsModal;
@end
@interface CALayer (LunavoDialogBorder)
@property CGFloat borderWidth;
@property CGColorRef borderColor;
@end
#endif
static void prepareLunavoDialog(UIViewController *controller){
  controller.modalPresentationStyle=UIModalPresentationOverFullScreen;
  controller.modalTransitionStyle=UIModalTransitionStyleCrossDissolve;
}
static void styleLunavoDialog(UIView *view){
  view.backgroundColor=rgb(LunavoPanel);rounded(view,24);
  view.layer.borderWidth=1;view.layer.borderColor=rgb(LunavoRaisedPanel).CGColor;
  view.accessibilityViewIsModal=1;
}
static NSUInteger dialogNameLength(NSString *text){
  NSUInteger n=0;for(NSUInteger i=0;i<text.length;i++,n++){
    unsigned short a=[text characterAtIndex:i];if(a<0xd800||a>0xdbff||i+1>=text.length)continue;
    unsigned short b=[text characterAtIndex:i+1];if(b>=0xdc00&&b<=0xdfff)i++;
  }return n;
}
static NSString *dialogTrimmed(NSString *text){return [text stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];}
static BOOL dialogValidName(NSString *trimmed,NSInteger limit){
  if(!trimmed.length||(limit>0&&dialogNameLength(trimmed)>(NSUInteger)limit))return 0;
  for(NSUInteger i=0;i<trimmed.length;i++){unsigned short c=[trimmed characterAtIndex:i];if(c<32||(c>=127&&c<=159))return 0;}
  return 1;
}
static double dialogActionWidth(UIButton *b){
  double width=[b.titleLabel sizeThatFits:(CGSize){10000,1000}].width+24;return width<64?64:width;
}
static void styleLunavoAction(UIButton *button,int kind){
  int bg=kind==2?0xaa2d36:kind?LunavoAccent:LunavoRaisedPanel;
  int fg=kind==2?0xffffff:kind?LunavoOnAccent:LunavoInk;
  button.backgroundColor=rgb(bg);rounded(button,18);[button setTitleColor:rgb(fg) forState:0];
  button.titleLabel.font=[UIFont systemFontOfSize:15 weight:.45];
  button.titleLabel.adjustsFontSizeToFitWidth=1;button.titleLabel.minimumScaleFactor=.82;
}
@interface LunavoDialog : UIViewController <UITextFieldDelegate>{
  UIScrollView *card,*body;UILabel *heading,*descriptionLabel,*counter,*fieldCaption;UIButton *backdrop;
  UITextField *input;NSMutableArray *buttons;
  BOOL completed;
}
@property(nonatomic,copy) NSString *caption,*note,*hint,*preset,*inputLabel,*counterSuffix;
@property(nonatomic,copy) NSArray *actions;
@property(nonatomic) NSInteger primary,destructive,maxLength,cancel;
@property(nonatomic,copy) void (^selected)(NSInteger,NSString *);
@end
@implementation LunavoDialog
- (void)viewDidLoad{
  [super viewDidLoad];self.view.backgroundColor=visualColor(0,.44);
  backdrop=[UIButton buttonWithType:0];backdrop.isAccessibilityElement=0;[backdrop addTarget:self action:@selector(outside) forControlEvents:TAP];[self.view addSubview:backdrop];
  card=[UIScrollView new];styleLunavoDialog(card);[self.view addSubview:card];
  body=[UIScrollView new];[card addSubview:body];
  heading=label(body,R(0,0,1,1),self.caption,24,LunavoInk);
  heading.font=[[UIFontMetrics defaultMetrics] scaledFontForFont:[UIFont systemFontOfSize:24 weight:.6]];heading.numberOfLines=0;
  descriptionLabel=label(body,R(0,0,1,1),self.note,14,LunavoMutedInk);
  descriptionLabel.font=[[UIFontMetrics defaultMetrics] scaledFontForFont:[UIFont systemFontOfSize:14 weight:.1]];descriptionLabel.numberOfLines=0;
  if(self.hint){fieldCaption=label(body,R(0,0,1,1),self.inputLabel?:self.hint,14,LunavoInk);fieldCaption.numberOfLines=0;input=[UITextField new];input.text=self.preset?:@"";input.placeholder=self.hint;input.accessibilityLabel=self.inputLabel?:self.hint;input.textColor=rgb(LunavoInk);input.backgroundColor=rgb(LunavoRaisedPanel);rounded(input,14);input.autocorrectionType=1;input.autocapitalizationType=0;input.returnKeyType=9;input.delegate=self;
    UIView *pad=[UIView new];pad.frame=R(0,0,12,1);input.leftView=pad;input.leftViewMode=3;[input addTarget:self action:@selector(edit) forControlEvents:1<<17];[body addSubview:input];
    if(self.maxLength>0)counter=label(body,R(0,0,1,1),@"",14,LunavoMutedInk);
  }
  buttons=[NSMutableArray new];
  for(NSUInteger i=0;i<self.actions.count;i++){UIButton *b=[UIButton buttonWithType:1];[b setTitle:self.actions[i] forState:0];
    styleLunavoAction(b,(NSInteger)i==self.destructive?2:(NSInteger)i==self.primary);
    b.tag=i;[b addTarget:self action:@selector(choose:) forControlEvents:TAP];[card addSubview:b];[buttons addObject:b];}
  [self edit];
}
- (void)edit{
  if(!input||self.primary<0||self.primary>=(NSInteger)buttons.count)return;
  NSString *clean=dialogTrimmed(input.text);NSUInteger n=dialogNameLength(clean);
  BOOL valid=dialogValidName(clean,self.maxLength);
  UIButton *b=buttons[self.primary];b.enabled=valid;b.alpha=valid?1:.5;
  if(counter)counter.text=F(@"%lu / %ld%@",(unsigned long)n,(long)self.maxLength,self.counterSuffix?:@"");
}
- (BOOL)textFieldShouldReturn:(UITextField *)sender{if(self.primary>=0&&self.primary<(NSInteger)buttons.count)[self choose:buttons[self.primary]];return 0;}
- (void)choose:(UIButton *)b{
  if(completed||!b.enabled)return;completed=1;NSInteger i=b.tag;NSString *text=dialogTrimmed(input.text);[self.view endEditing:1];
  void (^done)(NSInteger,NSString *)=self.selected;self.selected=nil;
  [self dismissViewControllerAnimated:!UIAccessibilityIsReduceMotionEnabled() completion:^{if(done)done(i,text);}];
}
- (void)outside { if(self.cancel>=0&&self.actions.count>1)[self accessibilityPerformEscape]; }
- (BOOL)accessibilityPerformEscape{if(self.cancel<0||self.cancel>=(NSInteger)buttons.count)return 0;[self choose:buttons[self.cancel]];return 1;}
- (void)viewDidLayoutSubviews{
  [super viewDidLayoutSubviews];CGRect bounds=self.view.bounds,k=self.view.keyboardLayoutGuide.layoutFrame;
  backdrop.frame=bounds;UIEdgeInsets safe=self.view.safeAreaInsets;double top=safe.top,h=bounds.size.height-top-safe.bottom;
  if(input&&k.size.height>safe.bottom+1&&k.origin.y>top&&k.origin.y<top+h)h=k.origin.y-top;
  double w=bounds.size.width-safe.left-safe.right;
  LunavoDialogLayout g=dialogLayout(w,h,0,(int)buttons.count,0);
  double inner=g.inner,y=0;
  double th=[heading sizeThatFits:(CGSize){inner,10000}].height;heading.frame=R(0,0,inner,th);y=th;
  if(self.note.length){double bh=[descriptionLabel sizeThatFits:(CGSize){inner,10000}].height;y+=10;descriptionLabel.frame=R(0,y,inner,bh);y+=bh;}
  if(input){double fh=[fieldCaption sizeThatFits:(CGSize){inner,10000}].height;fieldCaption.frame=R(0,y+10,inner,fh);y+=fh+10;input.frame=R(0,y+6,inner,48);y+=54;if(counter){counter.frame=R(0,y+4,inner,22);y+=26;}}
  double required=buttons.count?(buttons.count-1)*8:0;for(NSUInteger i=0;i<buttons.count;i++)required+=dialogActionWidth(buttons[i]);
  BOOL stack=required>inner;
  double oldBody=body.frame.size.height;g=dialogLayout(w,h,y,(int)buttons.count,stack);
  card.frame=R(safe.left+(w-g.width)/2,top+(h-g.cardHeight)/2,g.width,g.cardHeight);
  card.scrollEnabled=g.wholeScroll;card.contentSize=(CGSize){g.width,g.contentHeight};
  if(!g.wholeScroll&&card.contentOffset.y!=0)card.contentOffset=(CGPoint){0,0};
  body.scrollEnabled=!g.wholeScroll;body.frame=R(g.pad,g.pad,inner,g.bodyH);body.contentSize=(CGSize){inner,y};
  if(input&&[input isFirstResponder]&&oldBody!=g.bodyH){
    if(g.wholeScroll)[card scrollRectToVisible:[body convertRect:input.frame toView:card] animated:0];
    else if(y>g.bodyH)[body scrollRectToVisible:input.frame animated:0];
  }
  double x=g.pad;for(NSUInteger i=0;i<buttons.count;i++){UIButton *b=buttons[i];double bw=dialogActionWidth(b);if(bw>inner)bw=inner;b.frame=g.stacked?R(g.pad,g.footerY+i*56,inner,48):R(x,g.footerY,bw,48);x+=bw+8;}
}
#ifdef LUNAVO_CI_OFFLINE
- (void)assertPlaylistFormAndSave:(NSString *)name width:(double)w height:(double)h {
  self.view.frame=R(0,0,w,h);[self.view setNeedsLayout];[self.view layoutIfNeeded];[self viewDidLayoutSubviews];
  NSCAssert(input&&buttons.count==2&&self.maxLength==100&&[heading.text isEqualToString:@"Новый плейлист"],@"Expected real playlist entry point");
  UIButton *cancel=buttons[0],*confirm=buttons[1];NSCAssert(!confirm.enabled&&[cancel.titleLabel.text isEqualToString:@"Отмена"]&&[confirm.titleLabel.text isEqualToString:@"Создать"],@"Empty form/action mismatch");
  input.text=[@"x" stringByPaddingToLength:101 withString:@"x" startingAtIndex:0];[self edit];NSCAssert(!confirm.enabled,@"Length limit not enforced");
  input.text=[@"😀" stringByPaddingToLength:200 withString:@"😀" startingAtIndex:0];[self edit];NSCAssert(confirm.enabled,@"100 emoji must match desktop count");
  input.text=@"x\ty";[self edit];NSCAssert(!confirm.enabled,@"Control characters accepted");
  input.text=@"  В дорогу  ";[self edit];NSCAssert(confirm.enabled,@"Valid playlist rejected");
  NSCAssert(card.frame.origin.x>=11.9&&CGRectGetMaxY(card.frame)<=h&&CGRectGetMaxY(body.frame)<confirm.frame.origin.y&&CGRectGetMaxY(confirm.frame)<=card.bounds.size.height&&confirm.bounds.size.height>=44,@"Footer inside scroll or clipped");
  UIGraphicsImageRenderer *renderer=[[UIGraphicsImageRenderer alloc] initWithSize:self.view.bounds.size];
  UIImage *proof=[renderer imageWithActions:^(UIGraphicsImageRendererContext *ctx){[self.view.layer renderInContext:ctx.CGContext];}];
  NSString *path=[NSHomeDirectory() stringByAppendingPathComponent:F(@"tmp/DialogProof-%@.png",name)];NSCAssert([UIImagePNGRepresentation(proof) writeToFile:path atomically:YES],@"Dialog capture failed");
}
#endif
@end
static LunavoDialog *makeDialog(NSString *title,NSString *note,NSArray *actions,NSInteger primary,NSInteger destructive,NSInteger cancel,void (^selected)(NSInteger,NSString *)){
  LunavoDialog *d=[LunavoDialog new];d.caption=title;d.note=note;d.actions=actions;d.primary=primary;d.destructive=destructive;d.cancel=cancel;d.selected=selected;prepareLunavoDialog(d);return d;
}
