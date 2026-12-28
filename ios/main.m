#import <UIKit/UIKit.h>
void mini_drive(const char*, const char*, void (*)(const char*));
static void out(const char *s) { fprintf(stderr, "%s\n", s); }
@interface D : UIResponder <UIApplicationDelegate> @property (strong) UIWindow *window; @end
@implementation D
- (BOOL)application:(UIApplication *)a didFinishLaunchingWithOptions:(NSDictionary *)o {
  self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
  self.window.rootViewController = [UIViewController new]; self.window.rootViewController.view.backgroundColor = UIColor.brownColor;
  [self.window makeKeyAndVisible];
  NSArray *args = NSProcessInfo.processInfo.arguments;
  [NSThread detachNewThreadWithBlock:^{ sleep(2); for (NSUInteger i = 1; i + 1 < args.count; i += 2) mini_drive([args[i] UTF8String], [args[i+1] UTF8String], out); out("DONE"); exit(0); }];
  return YES; }
@end
int main(int c, char **v) { @autoreleasepool { return UIApplicationMain(c, v, nil, @"D"); } }
