def fixture(long_course=False):
    courses = []
    if long_course:
        from datetime import date
        today = date.today()
        start = today.toordinal() - today.weekday()
        courses = [dict(id="long", termId="test", name="超长课程名称与跨学科软件工程设计实践课程" * 3,
                        teacher="教师姓名", location="教学楼一号楼第四百零一教室",
                        dayOfWeek=today.isoweekday(), startSection=1, sectionSpan=2,
                        weeksBitmap=1, colorIndex=0, note="")]
        courses.append(dict(courses[0],id="overlap",name="重叠课程与多列布局验证"))
        courses.append(dict(courses[0],id="weekend",name="周末课程布局验证",dayOfWeek=7))
        term = dict(termId="test", label="测试学期", startDate=date.fromordinal(start).isoformat(), totalWeeks=18, isCurrent=True)
    else:
        term = None
    return dict(auth=dict(loggedIn=False, studentId=None, displayName=None, mode="ylu_web",
                          cookieCount=0, lastSyncAt=None, keyBackend="test"),
                endpoints=dict(portalBase="", campusBase="", casLoginUrl="", webvpnPrefix=None, allowedHosts=[]),
                timetable=dict(term=term, terms=[term] if term else [], currentWeek=1, courses=courses,
                               sectionTimes=[dict(section=1, start="08:00", end="08:45")]),
                scores=[], gpa=dict(scale="standard4", gpa=0, weightedAvgScore=0, totalCredits=0,
                                    passedCredits=0, courseCount=0, excludedCount=0),
                exams=[], notifications=[], todos=[], lightApps=[], widgetSnapshotPath=None,
                widgetUpdatedAt=None, dbPath="test", moduleStatuses=[])
