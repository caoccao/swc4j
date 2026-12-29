/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */


package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.clazz.*;
import com.caoccao.swc4j.ast.enums.Swc4jAstMethodKind;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsThisType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeAnn;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Modifier;
import java.util.*;

/**
 * Collects the superclasses, the fields, the constructors and the methods of all classes, and the functions and
 * the variables of the namespaces.
 * <p>
 * The declarations are complete before any code is generated. The members are collected in an order that lets the type
 * of an initializer or of an inferred result use the declarations it needs: superclasses, fields, constructors,
 * methods and variables with a type annotation, and finally those without one.
 */
public final class ClassCollector {
    private final ByteCodeCompiler compiler;
    /**
     * The number of declared overloads by class and method. They precede the overloads for default arguments, so
     * that a declared method wins.
     */
    private final Map<String, Integer> declaredCounts = new HashMap<>();

    /**
     * Instantiates a new class collector.
     *
     * @param compiler the compiler
     */
    public ClassCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static void collectReturnStmts(ISwc4jAst ast, List<Swc4jAstReturnStmt> returnStmts) {
        if (ast instanceof Swc4jAstReturnStmt returnStmt) {
            returnStmts.add(returnStmt);
        } else if (!(ast instanceof ISwc4jAstExpr) && !(ast instanceof ISwc4jAstDecl)) {
            // Expressions and declarations contain the return statements of other functions only
            ast.getChildNodes().forEach(child -> collectReturnStmts(child, returnStmts));
        }
    }

    /**
     * Get the name of a private member in the class file. It is the name without the leading #, unless the class has a
     * public member with that name.
     */
    private static String getJvmName(String name, Set<String> publicNames) {
        return JvmNameUtils.encode(publicNames.contains(name) ? MemberResolver.getPrivateName(name) : name);
    }

    private static Set<String> getMethodNames(Swc4jAstClass clazz) {
        Set<String> names = new HashSet<>();
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (member instanceof Swc4jAstClassMethod classMethod) {
                names.add(AstUtils.extractPropertyName(classMethod.getKey()));
            }
        }
        return names;
    }

    /**
     * Get the name of a private method in the class file.
     *
     * @param clazz the class
     * @param name  the name without the leading #
     * @return the method name
     */
    public static String getPrivateMethodName(Swc4jAstClass clazz, String name) {
        return getJvmName(name, getMethodNames(clazz));
    }

    /**
     * Check if a method returns its receiver, so that the type of a call is the type of the receiver.
     */
    private static boolean isReturningThis(Swc4jAstFunction function) {
        if (function.getReturnType().isPresent()) {
            return function.getReturnType().get().getTypeAnn() instanceof Swc4jAstTsThisType;
        }
        List<Swc4jAstReturnStmt> returnStmts = new ArrayList<>();
        function.getBody().ifPresent(body -> collectReturnStmts(body, returnStmts));
        return !returnStmts.isEmpty() && returnStmts.stream().allMatch(returnStmt -> returnStmt.getArg()
                .map(AstUtils::stripParentheses).orElse(null) instanceof Swc4jAstThisExpr);
    }

    /**
     * Check that a class is not its own superclass.
     */
    private void checkHierarchy(ClassInfo classInfo) throws Swc4jByteCodeCompilerException {
        String internalName = classInfo.typeInfo.getInternalName();
        Deque<String> pendingTypes = new ArrayDeque<>(ClassHierarchyUtils.getSuperTypes(compiler, internalName));
        Set<String> visitedTypes = new HashSet<>();
        while (!pendingTypes.isEmpty()) {
            String superType = pendingTypes.remove();
            if (superType.equals(internalName)) {
                throw getException(classInfo.clazz, "Class " + classInfo.typeInfo.getAlias() + " extends itself");
            }
            if (visitedTypes.add(superType)) {
                pendingTypes.addAll(ClassHierarchyUtils.getSuperTypes(compiler, superType));
            }
        }
    }

    /**
     * Collect the members of all classes, functions and variables of the program.
     *
     * @param declarations the declarations
     * @throws Swc4jByteCodeCompilerException if the type of a member cannot be resolved or a class is not valid
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        declaredCounts.clear();
        var registry = compiler.getMemory().getScopedJavaTypeRegistry();
        List<ClassInfo> classInfos = new ArrayList<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstClassDecl classDecl) {
                String internalName = declaration.getQualifiedName(classDecl.getIdent().getSym()).replace('.', '/');
                classInfos.add(new ClassInfo(classDecl.getClazz(), declaration.packageName(),
                        registry.resolveByInternalName(internalName), null));
            }
        }
        List<PendingMember> pendingMembers = new ArrayList<>();
        var functionRegistry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        for (String packageName : functionRegistry.getPackages()) {
            String className = functionRegistry.getDummyClassName(packageName);
            String internalName = packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            ClassInfo classInfo =
                    new ClassInfo(null, packageName, registry.resolveByInternalName(internalName), null);
            for (Swc4jAstVarDecl varDecl : functionRegistry.getVariables(packageName)) {
                for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
                    pendingMembers.add(new VariableInfo(classInfo, varDecl, declarator));
                }
            }
            for (Swc4jAstFnDecl fnDecl : functionRegistry.getFunctions(packageName)) {
                String name = fnDecl.getIdent().getSym();
                pendingMembers.add(new ClassMethodInfo(classInfo, fnDecl.getFunction(), name,
                        JvmNameUtils.encode(name), true, false, MemberAccess.PUBLIC, Swc4jAstMethodKind.Method));
            }
        }
        collectMembers(classInfos, pendingMembers);
    }

    private void collectConstructors(ClassInfo classInfo, Map<String, ClassInfo> pendingClasses)
            throws Swc4jByteCodeCompilerException {
        if (pendingClasses.remove(classInfo.typeInfo.getInternalName()) == null) {
            return;
        }
        // An implicit constructor has the parameters of the superclass constructor, so the superclass is first
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, classInfo.typeInfo.getInternalName());
        ClassInfo superClassInfo = pendingClasses.get(superClass);
        if (superClassInfo != null) {
            collectConstructors(superClassInfo, pendingClasses);
        }
        List<MethodInfo> constructors = new ArrayList<>();
        inClass(classInfo, () -> {
            for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
                if (member instanceof Swc4jAstConstructor constructor && constructor.getBody().isPresent()) {
                    constructors.addAll(MethodSignatureUtils.getSignatures(compiler, ConstantJavaMethod.METHOD_INIT, getConstructorPats(constructor),
                            compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(ConstantJavaType.ABBR_VOID),
                            false, false, MemberAccess.of(constructor.getAccessibility()), false));
                }
            }
        });
        if (constructors.isEmpty()) {
            for (MethodInfo superConstructor : compiler.getMemberResolver().getConstructors(superClass)) {
                if (superConstructor.access() != MemberAccess.PRIVATE) {
                    constructors.add(new MethodInfo(
                            ConstantJavaMethod.METHOD_INIT, superConstructor.descriptor(), ConstantJavaType.ABBR_VOID,
                            false, superConstructor.isVarArgs(), false, MemberAccess.PUBLIC,
                            superConstructor.signature()));
                }
            }
        }
        for (MethodInfo constructor : constructors) {
            classInfo.typeInfo.addMethod(ConstantJavaMethod.METHOD_INIT, constructor);
        }
    }

    private void collectFields(ClassInfo classInfo) throws Swc4jByteCodeCompilerException {
        Set<String> publicNames = new HashSet<>();
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstClassProp classProp) {
                publicNames.add(getMemberName(classProp.getKey()));
            } else if (member instanceof Swc4jAstConstructor constructor) {
                for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
                    if (param instanceof Swc4jAstTsParamProp tsParamProp && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
                        publicNames.add(compiler.getTypeResolver().extractParameterName(pat));
                    }
                }
            }
        }
        JavaTypeInfo typeInfo = classInfo.typeInfo;
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstClassProp classProp) {
                String name = getMemberName(classProp.getKey());
                typeInfo.addField(name, new FieldInfo(
                        JvmNameUtils.encode(name), getFieldDescriptor(classProp.getTypeAnn(), classProp.getValue()),
                        classProp.isStatic(), classProp.getValue(), MemberAccess.of(classProp.getAccessibility()),
                        classProp.isReadonly(), getFieldTypeInfo(classProp.getTypeAnn(), classProp.getValue())));
            } else if (member instanceof Swc4jAstPrivateProp privateProp) {
                String name = privateProp.getKey().getName();
                typeInfo.addField(MemberResolver.getPrivateName(name), new FieldInfo(
                        getJvmName(name, publicNames), getFieldDescriptor(privateProp.getTypeAnn(), privateProp.getValue()),
                        privateProp.isStatic(), privateProp.getValue(), MemberAccess.PRIVATE,
                        privateProp.isReadonly(), getFieldTypeInfo(privateProp.getTypeAnn(), privateProp.getValue())));
            } else if (member instanceof Swc4jAstConstructor constructor) {
                for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
                    // A parameter property is also a field with the declared access
                    if (param instanceof Swc4jAstTsParamProp tsParamProp && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
                        String name = compiler.getTypeResolver().extractParameterName(pat);
                        if (name != null && !name.isEmpty() && typeInfo.getField(name) == null) {
                            typeInfo.addField(name, new FieldInfo(
                                    name, compiler.getTypeResolver().extractParameterType(pat), false,
                                    Optional.empty(), MemberAccess.of(tsParamProp.getAccessibility()),
                                    tsParamProp.isReadonly(), compiler.getTypeResolver().extractGenericTypeInfo(
                                    compiler.getTypeResolver().getTypeAnn(VariableAnalyzer.getParameterPattern(pat)))));
                        }
                    }
                }
            } else if (member instanceof Swc4jAstAutoAccessor) {
                throw getException(member, "Auto accessors are not supported. Declare a field or a getter and a setter");
            }
        }
    }

    private void collectMembers(List<ClassInfo> classInfos, List<PendingMember> pendingMembers)
            throws Swc4jByteCodeCompilerException {
        for (ClassInfo classInfo : classInfos) {
            inClass(classInfo, () -> collectParents(classInfo));
        }
        for (ClassInfo classInfo : classInfos) {
            checkHierarchy(classInfo);
        }
        for (ClassInfo classInfo : classInfos) {
            inClass(classInfo, () -> collectFields(classInfo));
        }
        Map<String, ClassInfo> pendingClasses = new LinkedHashMap<>();
        for (ClassInfo classInfo : classInfos) {
            pendingClasses.put(classInfo.typeInfo.getInternalName(), classInfo);
        }
        for (ClassInfo classInfo : classInfos) {
            collectConstructors(classInfo, pendingClasses);
        }
        for (ClassInfo classInfo : classInfos) {
            Set<String> publicNames = getMethodNames(classInfo.clazz);
            for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod) {
                    String name = getMemberName(classMethod.getKey());
                    if (classMethod.isAbstract() && !classInfo.clazz.isAbstract()) {
                        throw getException(classMethod, "Only an abstract class can have the abstract method " + name);
                    }
                    pendingMembers.add(new ClassMethodInfo(classInfo, classMethod.getFunction(), name,
                            JvmNameUtils.encode(name), classMethod.isStatic(), classMethod.isAbstract(),
                            MemberAccess.of(classMethod.getAccessibility()), classMethod.getKind()));
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod) {
                    String name = privateMethod.getKey().getName();
                    pendingMembers.add(new ClassMethodInfo(classInfo, privateMethod.getFunction(),
                            MemberResolver.getPrivateName(name), getJvmName(name, publicNames),
                            privateMethod.isStatic(), privateMethod.isAbstract(), MemberAccess.PRIVATE,
                            privateMethod.getKind()));
                }
            }
        }
        // An overload signature has no code, only its implementation does
        pendingMembers.removeIf(member -> member instanceof ClassMethodInfo method
                && method.function.getBody().isEmpty() && !method.isAbstract);
        for (boolean isAnnotated : new boolean[]{true, false}) {
            // The result of one method can depend on the result of another one, so the rest is repeated
            int pendingCount;
            do {
                pendingCount = pendingMembers.size();
                Iterator<PendingMember> iterator = pendingMembers.iterator();
                while (iterator.hasNext()) {
                    PendingMember member = iterator.next();
                    if ((!isAnnotated || member.isAnnotated()) && collectPendingMember(member)) {
                        iterator.remove();
                    }
                }
            } while (pendingMembers.size() < pendingCount);
        }
    }

    /**
     * Collect the signatures of a method.
     */
    private void collectMethod(ClassMethodInfo method) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.pushTypeParameterScope(
                method.function.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null));
        compiler.getVariableAnalyzer().analyzeParameters(method.function);
        ReturnTypeInfo returnTypeInfo = compiler.getTypeResolver()
                .analyzeReturnType(method.function, method.function.getBody().orElse(null));
        List<ISwc4jAstPat> pats = method.function.getParams().stream().map(Swc4jAstParam::getPat).toList();
        String jvmName = method.jvmName;
        if (method.kind == Swc4jAstMethodKind.Getter) {
            jvmName = JvmNameUtils.getGetterName(method.name, returnTypeInfo.type() == ReturnType.BOOLEAN);
        } else if (method.kind == Swc4jAstMethodKind.Setter) {
            jvmName = JvmNameUtils.getSetterName(method.name);
            returnTypeInfo = compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(ConstantJavaType.ABBR_VOID);
        }
        List<MethodInfo> methodInfos = MethodSignatureUtils.getSignatures(
                compiler, jvmName, pats, returnTypeInfo, method.isStatic, method.isAbstract, method.access,
                 !method.isStatic && isReturningThis(method.function));
        JavaTypeInfo typeInfo = method.classInfo.typeInfo;
        String key = method.name;
        if (method.kind != Swc4jAstMethodKind.Method) {
            boolean isGetter = method.kind == Swc4jAstMethodKind.Getter;
            typeInfo.addProperty(method.name,
                    new PropertyInfo(isGetter ? methodInfos.get(0) : null, isGetter ? null : methodInfos.get(0)));
            // Java code and interfaces use the accessors as methods
            key = jvmName;
        }
        // The declared method is added before the overloads for its default arguments
        List<MethodInfo> overloads = typeInfo.getMethods().computeIfAbsent(key, name -> new ArrayList<>());
        overloads.add(declaredCounts.merge(typeInfo.getInternalName() + "." + key, 1, Integer::sum) - 1,
                methodInfos.get(0));
        overloads.addAll(methodInfos.subList(1, methodInfos.size()));
    }

    private void collectParents(ClassInfo classInfo) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = classInfo.typeInfo;
        typeInfo.setAbstract(classInfo.clazz.isAbstract());
        if (classInfo.clazz.getSuperClass().isPresent()) {
            ISwc4jAstExpr superClassExpr = classInfo.clazz.getSuperClass().get();
            JavaTypeInfo superTypeInfo = resolveParentTypeInfo(superClassExpr);
            if (superTypeInfo.isInterface()) {
                throw getException(superClassExpr, "Class " + typeInfo.getAlias()
                        + " cannot extend the interface " + superTypeInfo.getAlias() + ". Use implements");
            }
            Class<?> clazz = superTypeInfo.isDeclaredInTypeScript() ? null : compiler.getMemory().getClassResolver()
                    .resolveOrNull(superTypeInfo.getInternalName().replace('/', '.'));
            if (superTypeInfo.isEnum()
                    || clazz != null && (Modifier.isFinal(clazz.getModifiers()) || clazz.isSealed())) {
                throw getException(superClassExpr, "Class " + typeInfo.getAlias()
                        + " cannot extend the final class " + superTypeInfo.getInternalName().replace('/', '.'));
            }
            typeInfo.addParentTypeInfo(superTypeInfo);
        }
        for (Swc4jAstTsExprWithTypeArgs implementsExpr : classInfo.clazz.getImplements()) {
            JavaTypeInfo interfaceTypeInfo = resolveParentTypeInfo(implementsExpr.getExpr());
            if (!interfaceTypeInfo.isInterface()) {
                throw getException(implementsExpr, "Class " + typeInfo.getAlias() + " cannot implement "
                        + interfaceTypeInfo.getAlias() + ", because it is not an interface");
            }
            if (typeInfo.getParentTypeInfos().stream().noneMatch(
                    parent -> parent.getInternalName().equals(interfaceTypeInfo.getInternalName()))) {
                typeInfo.addParentTypeInfo(interfaceTypeInfo);
            }
        }
    }

    /**
     * Collect a method or a variable.
     *
     * @return false if its type depends on another one that is not collected yet. If there is no such one, the code
     * generation reports the error.
     */
    private boolean collectPendingMember(PendingMember member) throws Swc4jByteCodeCompilerException {
        boolean[] collected = {true};
        inClass(member.classInfo(), () -> {
            CompilationContext outerContext = compiler.getMemory().getCompilationContext();
            CompilationContext context = compiler.getMemory().pushCompilationContext(member.isStatic());
            try {
                context.enterClass(member.classInfo().typeInfo.getInternalName(), member.isStatic());
                context.inheritTypeParameters(outerContext);
                if (member instanceof ClassMethodInfo method) {
                    collectMethod(method);
                } else {
                    collectVariable((VariableInfo) member);
                }
            } catch (Swc4jByteCodeCompilerException e) {
                collected[0] = false;
            } finally {
                compiler.getMemory().popCompilationContext();
            }
        });
        return collected[0];
    }

    /**
     * Collect the field of a variable that is declared outside of functions and classes.
     */
    private void collectVariable(VariableInfo variable) throws Swc4jByteCodeCompilerException {
        Swc4jAstVarDeclarator declarator = variable.declarator;
        Swc4jAstBindingIdent bindingIdent = (Swc4jAstBindingIdent) declarator.getName();
        String name = bindingIdent.getId().getSym();
        variable.classInfo.typeInfo.addField(name, new FieldInfo(name,
                compiler.getTypeResolver().extractType(bindingIdent, declarator.getInit()), true, declarator.getInit(),
                MemberAccess.PUBLIC, variable.varDecl.getKind() == Swc4jAstVarDeclKind.Const,
                getFieldTypeInfo(bindingIdent.getTypeAnn(), declarator.getInit())));
    }

    private List<ISwc4jAstPat> getConstructorPats(Swc4jAstConstructor constructor) throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> pats = new ArrayList<>();
        for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
            pats.add(CodeGeneratorUtils.getConstructorPat(compiler, param));
        }
        return pats;
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private String getFieldDescriptor(Optional<Swc4jAstTsTypeAnn> typeAnn, Optional<ISwc4jAstExpr> initializer)
            throws Swc4jByteCodeCompilerException {
        if (typeAnn.isPresent()) {
            return compiler.getTypeResolver().mapTsTypeToDescriptor(typeAnn.get().getTypeAnn());
        }
        if (initializer.isPresent()) {
            try {
                String descriptor = compiler.getTypeResolver().inferTypeFromExpr(initializer.get());
                if (descriptor != null) {
                    return descriptor;
                }
            } catch (Swc4jByteCodeCompilerException e) {
                // The initializer uses a member that is not collected yet
            }
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    private GenericTypeInfo getFieldTypeInfo(Optional<Swc4jAstTsTypeAnn> typeAnn, Optional<ISwc4jAstExpr> initializer)
            throws Swc4jByteCodeCompilerException {
        if (typeAnn.isPresent() || initializer.isEmpty()) {
            return compiler.getTypeResolver().extractGenericTypeInfo(typeAnn);
        }
        try {
            return compiler.getTypeResolver().inferGenericTypeInfo(initializer.get());
        } catch (Swc4jByteCodeCompilerException e) {
            // The initializer uses a member that is not collected yet
            return null;
        }
    }

    private String getMemberName(ISwc4jAstPropName propName) throws Swc4jByteCodeCompilerException {
        String name = AstUtils.extractPropertyName(propName);
        if (name == null) {
            throw getException(propName, "The name of a class member has to be a constant: "
                    + AstUtils.getSourceText(compiler, propName));
        }
        return name;
    }

    private void inClass(ClassInfo classInfo, Action action) throws Swc4jByteCodeCompilerException {
        var memory = compiler.getMemory();
        CompilationContext context = memory.getCompilationContext();
        TypeParameterScope typeParameterScope = classInfo.clazz == null ? null
                : classInfo.clazz.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        memory.getScopedPackage().enterPackage(classInfo.packageName);
        context.pushTypeParameterScope(typeParameterScope);
        context.pushClass(classInfo.typeInfo.getInternalName());
        if (classInfo.localName != null) {
            memory.getScopedJavaTypeRegistry().enterLocalType(classInfo.localName, classInfo.typeInfo);
        }
        try {
            action.run();
        } finally {
            if (classInfo.localName != null) {
                memory.getScopedJavaTypeRegistry().exitLocalType();
            }
            context.popClass();
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            memory.getScopedPackage().exitScope();
        }
    }

    /**
     * Register a class expression, which is used at the same place.
     *
     * @param clazz        the class
     * @param localName    the name that is only known inside the class, or null
     * @param packageName  the current package
     * @param internalName the internal name of the class
     * @return the type info of the class
     * @throws Swc4jByteCodeCompilerException if the type of a member cannot be resolved or the class is not valid
     */
    public JavaTypeInfo registerClassExpr(
            Swc4jAstClass clazz, String localName, String packageName, String internalName)
            throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = new JavaTypeInfo(
                localName == null ? "class expression" : localName, packageName, internalName, JavaType.CLASS);
        typeInfo.setDeclaredInTypeScript(true);
        var memory = compiler.getMemory();
        memory.getScopedJavaTypeRegistry().registerClass(internalName.replace('/', '.'), typeInfo);
        // The variables and the class around the expression are not visible inside
        CompilationContext outerContext = memory.getCompilationContext();
        memory.pushCompilationContext(true).inheritTypeParameters(outerContext);
        try {
            collectMembers(List.of(new ClassInfo(clazz, packageName, typeInfo, localName)), new ArrayList<>());
        } finally {
            memory.popCompilationContext();
        }
        return typeInfo;
    }

    /**
     * Register a class or an interface, so that all other declarations can refer to it. The members are not known
     * yet.
     *
     * @param declaration the declaration
     * @param name        the simple name
     * @param type        the type
     * @return the type info
     */
    public JavaTypeInfo registerType(DeclarationCollector.Declaration declaration, String name, JavaType type) {
        String qualifiedName = declaration.getQualifiedName(name);
        JavaTypeInfo typeInfo = new JavaTypeInfo(name, declaration.packageName(), qualifiedName.replace('.', '/'), type);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.setExported(declaration.isExported());
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(qualifiedName, typeInfo);
        return typeInfo;
    }

    private JavaTypeInfo resolveParentTypeInfo(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        String qualifiedName = AstUtils.extractQualifiedName(expr);
        if (qualifiedName == null) {
            throw getException(expr, "A superclass or an interface has to be a class name, but got: "
                    + AstUtils.getSourceText(compiler, expr));
        }
        return compiler.getTypeResolver().resolveClass(expr, qualifiedName);
    }

    @FunctionalInterface
    private interface Action {
        void run() throws Swc4jByteCodeCompilerException;
    }

    /**
     * A member whose type can depend on other members.
     */
    private sealed interface PendingMember permits ClassMethodInfo, VariableInfo {
        ClassInfo classInfo();

        boolean isAnnotated();

        boolean isStatic();
    }

    /**
     * A class. The functions and the variables of a namespace are in a class without a declaration.
     */
    private record ClassInfo(Swc4jAstClass clazz, String packageName, JavaTypeInfo typeInfo, String localName) {
    }

    private record ClassMethodInfo(
            ClassInfo classInfo,
            Swc4jAstFunction function,
            String name,
            String jvmName,
            boolean isStatic,
            boolean isAbstract,
            MemberAccess access,
            Swc4jAstMethodKind kind) implements PendingMember {
        @Override
        public boolean isAnnotated() {
            return function.getReturnType().isPresent() || kind == Swc4jAstMethodKind.Setter;
        }
    }

    private record VariableInfo(
            ClassInfo classInfo,
            Swc4jAstVarDecl varDecl,
            Swc4jAstVarDeclarator declarator) implements PendingMember {
        @Override
        public boolean isAnnotated() {
            return ((Swc4jAstBindingIdent) declarator.getName()).getTypeAnn().isPresent();
        }

        @Override
        public boolean isStatic() {
            return true;
        }
    }
}
